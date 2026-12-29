use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex, MutexGuard};
use vibeterm_core::{CellSize, GridSize};
use vibeterm_pty::{Program, Session};
use vibeterm_ui::TabId;
use vibeterm_vt::{Colours, LinkSeen, Read, Settings, Terminal, View};

use crate::{
    error::Result,
    news::{Herald, News},
    stage::Stage,
};

const PIECE: usize = 1 << 16;
const LONGEST_UPDATE: Duration = Duration::from_millis(150);
const FOCUSED: &[u8] = b"\x1b[I";
const UNFOCUSED: &[u8] = b"\x1b[O";

pub struct Shell {
    pub tab: TabId,
    pub program: String,
    terminal: Mutex<Terminal>,
    updated: Condvar,
    session: Session,
    read: AtomicU64,
}

impl Shell {
    pub fn start(
        tab: TabId,
        program: &Program,
        folder: Option<&Path>,
        settings: Settings,
        colours: Colours,
        stage: &Arc<Stage>,
        herald: &Herald,
    ) -> Result<Arc<Self>> {
        let session = Session::start(program, folder, settings.size, settings.cell)?;
        let shell = Arc::new(Self {
            tab,
            program: program
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            terminal: Mutex::new(Terminal::new(settings, colours)),
            updated: Condvar::new(),
            session,
            read: AtomicU64::new(0),
        });

        let read = Arc::clone(&shell);
        let stage = Arc::clone(stage);
        let herald = herald.clone();

        thread::spawn(move || {
            read.read_all(&stage, &herald);
            herald.tell(News::Ended(read.tab));
            read.session.bury();
        });

        Ok(shell)
    }

    pub fn bytes_read(&self) -> u64 {
        self.read.load(Ordering::Relaxed)
    }

    pub fn terminal(&self) -> MutexGuard<'_, Terminal> {
        self.terminal.lock()
    }

    pub fn look(&self, view: &mut View, pointed: Option<&LinkSeen>) {
        let mut terminal = self.terminal.lock();

        if let Some(since) = terminal.synchronized_since() {
            let until = since + LONGEST_UPDATE;

            if Instant::now() < until {
                self.updated.wait_until(&mut terminal, until);
            }
        }

        terminal.look(view, pointed);
    }

    pub fn write(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }

        if let Err(error) = self.session.write(bytes) {
            tracing::debug!(
                error = &error as &dyn std::error::Error,
                "nothing was written"
            );
        }
    }

    pub fn resize(&self, size: GridSize, cell: CellSize) {
        let mut terminal = self.terminal.lock();

        if terminal.size() == size && terminal.cell() == cell {
            return;
        }

        terminal.resize(size, cell);

        let replies = terminal.take_replies();

        drop(terminal);

        if let Err(error) = self.session.resize(size, cell) {
            tracing::debug!(
                error = &error as &dyn std::error::Error,
                "the size was not told"
            );
        }

        self.write(&replies);
    }

    pub fn end_what_was_under_way(&self, herald: &Herald) {
        let events = {
            let mut terminal = self.terminal.lock();

            terminal.end_what_was_under_way();
            terminal.take_events()
        };

        for event in events {
            herald.tell(News::Said {
                tab: self.tab,
                event,
            });
        }
    }

    pub fn wear(&self, colours: Colours) {
        let mut terminal = self.terminal.lock();

        terminal.wear(colours);

        let replies = terminal.take_replies();

        drop(terminal);
        self.write(&replies);
    }

    pub fn tell_focus(&self, is_focused: bool) {
        if self.terminal.lock().modes().focus_told {
            self.write(if is_focused { FOCUSED } else { UNFOCUSED });
        }
    }

    pub fn running(&self) -> Option<String> {
        self.session.running()
    }

    pub fn folder(&self, host: &str) -> Option<PathBuf> {
        let told = self.terminal.lock().folder().cloned();

        told.filter(|folder| {
            let is_here =
                folder.host.is_empty() || folder.host == "localhost" || folder.host == host;

            is_here && folder.path.is_dir()
        })
        .map(|folder| folder.path)
        .or_else(|| self.session.folder())
    }

    pub fn hang_up(&self) {
        self.session.hang_up();
    }

    fn read_all(&self, stage: &Stage, herald: &Herald) {
        let mut bytes = vec![0; PIECE];

        loop {
            match self.session.read(&mut bytes) {
                Ok(0) => return,

                Ok(length) => {
                    self.read.fetch_add(length as u64, Ordering::Relaxed);
                    self.take(&bytes[..length], stage, herald);
                }

                Err(error) => {
                    tracing::warn!(error = &error as &dyn std::error::Error, "a session broke");
                    return;
                }
            }
        }
    }

    fn take(&self, bytes: &[u8], stage: &Stage, herald: &Herald) {
        let mut left = bytes;

        while !left.is_empty() {
            let mut terminal = self.terminal.lock();

            let Read { length, job } = terminal.read(left);

            left = &left[length..];

            if let Some(job) = job {
                let done = MutexGuard::unlocked_fair(&mut terminal, || job.done());

                terminal.take_picture(done);
            }

            let replies = terminal.take_replies();
            let events = terminal.take_events();

            if terminal.synchronized_since().is_none() {
                self.updated.notify_one();
            }

            MutexGuard::unlock_fair(terminal);
            self.write(&replies);
            stage.touched(self.tab);

            for event in events {
                herald.tell(News::Said {
                    tab: self.tab,
                    event,
                });
            }
        }
    }
}
