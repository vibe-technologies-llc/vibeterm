use std::{io, mem, os::fd::OwnedFd, process::Child, sync::Arc, thread};

use parking_lot::Mutex;
use rustix::{
    event::{EventfdFlags, PollFd, PollFlags, eventfd, poll},
    io::Errno,
};

struct Waited {
    child: Child,
    exited: Arc<OwnedFd>,
}

struct Watch {
    pending: Vec<Waited>,
    woken: Option<Arc<OwnedFd>>,
}

static WATCH: Mutex<Watch> = Mutex::new(Watch {
    pending: Vec::new(),
    woken: None,
});

pub fn leave(child: Child, exited: Arc<OwnedFd>) {
    let to_start = {
        let mut watch = WATCH.lock();

        watch.pending.push(Waited { child, exited });

        match &watch.woken {
            Some(woken) => {
                let _ = rustix::io::write(&**woken, &1_u64.to_ne_bytes());
                None
            }

            None => match eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK) {
                Ok(woken) => {
                    let woken = Arc::new(woken);

                    watch.woken = Some(Arc::clone(&woken));
                    Some(woken)
                }

                Err(error) => {
                    tracing::warn!(
                        error = &io::Error::from(error) as &dyn std::error::Error,
                        "could not watch a child that stayed behind"
                    );
                    None
                }
            },
        }
    };

    if let Some(woken) = to_start
        && let Err(error) = thread::Builder::new()
            .name("vibeterm-reap".into())
            .spawn(move || reap_all(woken))
    {
        WATCH.lock().woken = None;
        tracing::warn!(
            error = &error as &dyn std::error::Error,
            "could not start watching a child that stayed behind"
        );
    }
}

fn reap_all(woken: Arc<OwnedFd>) {
    let mut kept = Vec::new();

    loop {
        let incoming = {
            let mut watch = WATCH.lock();

            if watch.pending.is_empty() && kept.is_empty() {
                watch.woken = None;
                return;
            }

            mem::take(&mut watch.pending)
        };

        for mut one in incoming {
            if matches!(one.child.try_wait(), Ok(None)) {
                kept.push(one);
            }
        }

        if kept.is_empty() {
            continue;
        }

        let mut watched = Vec::with_capacity(kept.len() + 1);

        watched.push(PollFd::new(&*woken, PollFlags::IN));

        for one in &kept {
            watched.push(PollFd::new(&*one.exited, PollFlags::IN));
        }

        match poll(&mut watched, None) {
            Ok(_) => {}
            Err(Errno::INTR) => continue,

            Err(error) => {
                let mut watch = WATCH.lock();

                watch.pending.extend(kept);
                watch.woken = None;
                tracing::warn!(
                    error = &io::Error::from(error) as &dyn std::error::Error,
                    "stopped watching children that stayed behind"
                );
                return;
            }
        }

        if !watched[0].revents().is_empty() {
            let _ = rustix::io::read(&*woken, &mut [0_u8; 8]);
        }

        let ready: Vec<PollFlags> = watched[1..].iter().map(PollFd::revents).collect();

        drop(watched);

        let mut index = 0;

        kept.retain_mut(|one| {
            let flags = ready[index];

            index += 1;

            if flags.is_empty() {
                return true;
            }

            if flags.contains(PollFlags::NVAL) {
                return false;
            }

            matches!(one.child.try_wait(), Ok(None))
        });
    }
}
