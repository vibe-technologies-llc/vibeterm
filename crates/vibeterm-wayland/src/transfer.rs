use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read, Write},
    os::{
        fd::{AsFd, OwnedFd},
        unix::ffi::OsStringExt,
    },
    path::PathBuf,
    sync::{Arc, mpsc::Sender},
    thread::{self, JoinHandle},
    time::Duration,
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{OFlags, fcntl_getfl, fcntl_setfl},
    pipe::{PipeFlags, pipe_with},
};

use crate::{Clipboard, Waker};

const MOST_BYTES: usize = 64 << 20;
const PIECE: usize = 1 << 16;
const LONGEST_SILENCE: Duration = Duration::from_secs(5);
pub(crate) const FILES: &str = "text/uri-list";
pub(crate) const TEXT: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
    "TEXT",
];

#[derive(Clone, Copy, Debug)]
struct Bounds {
    most_bytes: usize,
    longest_silence: Duration,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            most_bytes: MOST_BYTES,
            longest_silence: LONGEST_SILENCE,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrived {
    pub from: Source,
    pub text: String,
    pub files: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Pasted(Clipboard),
    Dropped { x: i32, y: i32 },
}

pub(crate) fn preferred(offered: &[String]) -> Option<&str> {
    TEXT.iter()
        .find_map(|wanted| offered.iter().find(|offered| offered == wanted))
        .or_else(|| offered.iter().find(|offered| *offered == FILES))
        .map(String::as_str)
}

pub(crate) fn preferred_for_a_drop(offered: &[String]) -> Option<&str> {
    offered
        .iter()
        .find(|offered| *offered == FILES)
        .map(String::as_str)
        .or_else(|| preferred(offered))
}

pub(crate) fn pipe() -> Option<(OwnedFd, OwnedFd)> {
    pipe_with(PipeFlags::CLOEXEC).ok()
}

pub(crate) fn send(text: Arc<str>, into: OwnedFd) {
    send_within(text, into, Bounds::default());
}

fn send_within(text: Arc<str>, into: OwnedFd, bounds: Bounds) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut left = text.as_bytes();
        let mut file = File::from(into);

        if let Ok(flags) = fcntl_getfl(&file) {
            let _ = fcntl_setfl(&file, flags | OFlags::NONBLOCK);
        }

        while !left.is_empty() && is_ready(&file, PollFlags::OUT, bounds.longest_silence) {
            match file.write(&left[..left.len().min(PIECE)]) {
                Ok(written) => left = &left[written..],
                Err(error)
                    if matches!(
                        error.kind(),
                        io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                    ) => {}
                Err(_) => return,
            }
        }
    })
}

pub(crate) fn receive(
    from: OwnedFd,
    are_files: bool,
    source: Source,
    arrived: Sender<Arrived>,
    waker: Waker,
    once_read: impl FnOnce(bool) + Send + 'static,
) {
    receive_within(
        from,
        are_files,
        source,
        arrived,
        waker,
        Bounds::default(),
        once_read,
    );
}

fn receive_within(
    from: OwnedFd,
    are_files: bool,
    source: Source,
    arrived: Sender<Arrived>,
    waker: Waker,
    bounds: Bounds,
    once_read: impl FnOnce(bool) + Send + 'static,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let bytes = all_of(from, bounds);

        once_read(bytes.is_ok());

        let text = String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned();
        let files = if are_files {
            files_in(&text)
        } else {
            Vec::new()
        };
        let text = match source {
            _ if !are_files => text,
            Source::Pasted(_) => paths_in(&text),
            Source::Dropped { .. } => format!("{} ", paths_in(&text)),
        };

        if !text.is_empty() && text != " " {
            let _ = arrived.send(Arrived {
                from: source,
                text,
                files,
            });
        }

        waker.wake();
    })
}

fn all_of(from: OwnedFd, bounds: Bounds) -> io::Result<Vec<u8>> {
    let mut file = File::from(from);
    let mut bytes = Vec::new();
    let mut piece = vec![0; PIECE];

    loop {
        if !is_ready(&file, PollFlags::IN, bounds.longest_silence) {
            return Err(io::ErrorKind::TimedOut.into());
        }

        match file.read(&mut piece) {
            Ok(0) => return Ok(bytes),

            Ok(length) => {
                bytes.extend_from_slice(&piece[..length]);

                if bytes.len() > bounds.most_bytes {
                    return Err(io::ErrorKind::FileTooLarge.into());
                }
            }

            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

fn is_ready(file: &File, wanted: PollFlags, longest_silence: Duration) -> bool {
    let longest = Timespec {
        tv_sec: i64::try_from(longest_silence.as_secs()).unwrap_or(i64::MAX),
        tv_nsec: longest_silence.subsec_nanos().into(),
    };

    poll(
        &mut [PollFd::from_borrowed_fd(file.as_fd(), wanted)],
        Some(&longest),
    )
    .is_ok_and(|ready| ready > 0)
}

fn files_in(list: &str) -> Vec<PathBuf> {
    list.lines()
        .filter_map(|line| line.trim().strip_prefix("file://"))
        .filter_map(|rest| rest.get(rest.find('/')?..))
        .map(|path| PathBuf::from(OsString::from_vec(bytes_without_percents(path))))
        .collect()
}

fn paths_in(list: &str) -> String {
    list.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|address| match address.strip_prefix("file://") {
            Some(rest) => {
                let path = rest.find('/').map_or(rest, |start| &rest[start..]);

                quoted(&without_percents(path))
            }

            None => quoted(address),
        })
        .collect::<Vec<String>>()
        .join(" ")
}

fn without_percents(path: &str) -> String {
    String::from_utf8_lossy(&bytes_without_percents(path)).into_owned()
}

fn bytes_without_percents(path: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();

    while let Some((byte, after)) = rest.split_first() {
        let escaped = (*byte == b'%')
            .then(|| after.get(..2))
            .flatten()
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());

        match escaped {
            Some(escaped) => {
                bytes.push(escaped);
                rest = &after[2..];
            }

            None => {
                bytes.push(*byte);
                rest = after;
            }
        }
    }

    bytes
}

pub fn quoted(path: &str) -> String {
    let is_plain = path
        .chars()
        .all(|letter| letter.is_alphanumeric() || "/._-+:@%,=~".contains(letter));

    if is_plain {
        path.to_owned()
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs::File,
        io::{Read, Write},
        path::PathBuf,
        sync::{Arc, mpsc::channel},
        time::{Duration, Instant},
    };

    use rustix::event::{PollFd, PollFlags, Timespec, poll};

    use super::{
        Arrived, Bounds, Source, paths_in, pipe, preferred, receive, receive_within, send,
        send_within,
    };
    use crate::{Clipboard, Waker};

    const SHORT: Bounds = Bounds {
        most_bytes: 128,
        longest_silence: Duration::from_millis(50),
    };

    fn is_woken(waker: &Waker) -> bool {
        let now = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };

        poll(
            &mut [PollFd::from_borrowed_fd(waker.fd(), PollFlags::IN)],
            Some(&now),
        )
        .is_ok_and(|ready| ready > 0)
    }

    #[test]
    fn text_goes_through_a_pipe_whole_though_it_does_not_fit_in_it() {
        let text = "mauve ".repeat(100_000);
        let (from, into) = pipe().unwrap();
        let (arrived, arriving) = channel();
        let source = Source::Pasted(Clipboard::Clipboard);

        send(Arc::from(text.as_str()), into);
        receive(from, false, source, arrived, Waker::new().unwrap(), |_| {});

        assert_eq!(
            arriving.recv_timeout(Duration::from_secs(10)).unwrap(),
            Arrived {
                from: source,
                text,
                files: Vec::new(),
            }
        );
    }

    #[test]
    fn files_become_paths_a_shell_reads_back() {
        assert_eq!(
            paths_in(
                "# from a file manager\r\nfile:///a/b%20c.txt\r\nfile://box/d\r\nfile:///it%27s\r\n"
            ),
            "'/a/b c.txt' /d '/it'\\''s'"
        );
    }

    #[test]
    fn files_let_go_of_leave_room_for_the_next_and_their_giver_is_told_once_they_are_read() {
        let (from, into) = pipe().unwrap();
        let (arrived, arriving) = channel();
        let (read, is_read) = channel();
        let source = Source::Dropped { x: 1, y: 2 };

        send(Arc::from("file:///a/b\r\n"), into);
        receive(
            from,
            true,
            source,
            arrived,
            Waker::new().unwrap(),
            move |is_whole| {
                read.send(is_whole).unwrap();
            },
        );

        let longest = Duration::from_secs(10);

        assert_eq!(
            arriving.recv_timeout(longest).unwrap(),
            Arrived {
                from: source,
                text: "/a/b ".to_owned(),
                files: vec![PathBuf::from("/a/b")],
            }
        );
        assert_eq!(is_read.recv_timeout(longest), Ok(true));
    }

    #[test]
    fn utf_8_is_preferred_and_a_picture_is_never_taken_for_text() {
        let offered = |kinds: &[&str]| {
            kinds
                .iter()
                .map(|kind| (*kind).to_owned())
                .collect::<Vec<String>>()
        };

        assert_eq!(
            preferred(&offered(&["STRING", "text/plain;charset=utf-8"])),
            Some("text/plain;charset=utf-8")
        );
        assert_eq!(preferred(&offered(&["image/png"])), None);
    }

    #[test]
    fn a_peer_that_falls_silent_pastes_nothing_half_sent_and_wakes_the_window() {
        let (from, into) = pipe().unwrap();
        let (arrived, arriving) = channel();
        let (read, is_read) = channel();
        let waker = Waker::new().unwrap();
        let mut peer = File::from(into);

        peer.write_all(b"half sent").unwrap();

        let worker = receive_within(
            from,
            false,
            Source::Pasted(Clipboard::Clipboard),
            arrived,
            waker.clone(),
            SHORT,
            move |is_whole| {
                read.send(is_whole).unwrap();
            },
        );

        worker.join().unwrap();
        drop(peer);

        assert!(arriving.try_recv().is_err());
        assert_eq!(is_read.try_recv(), Ok(false));
        assert!(is_woken(&waker));
    }

    #[test]
    fn a_peer_that_sends_more_than_the_limit_is_refused_and_wakes_the_window() {
        let (from, into) = pipe().unwrap();
        let (arrived, arriving) = channel();
        let (read, is_read) = channel();
        let waker = Waker::new().unwrap();
        let mut peer = File::from(into);

        peer.write_all(&[b'a'; SHORT.most_bytes + 1]).unwrap();

        let worker = receive_within(
            from,
            false,
            Source::Pasted(Clipboard::Clipboard),
            arrived,
            waker.clone(),
            SHORT,
            move |is_whole| {
                read.send(is_whole).unwrap();
            },
        );

        worker.join().unwrap();
        drop(peer);

        assert!(arriving.try_recv().is_err());
        assert_eq!(is_read.try_recv(), Ok(false));
        assert!(is_woken(&waker));
    }

    #[test]
    fn a_peer_that_hangs_up_at_once_pastes_nothing_and_wakes_the_window() {
        let (from, into) = pipe().unwrap();
        let (arrived, arriving) = channel();
        let (read, is_read) = channel();
        let waker = Waker::new().unwrap();

        drop(into);

        let worker = receive_within(
            from,
            false,
            Source::Pasted(Clipboard::Clipboard),
            arrived,
            waker.clone(),
            SHORT,
            move |is_whole| {
                read.send(is_whole).unwrap();
            },
        );

        worker.join().unwrap();

        assert!(arriving.try_recv().is_err());
        assert_eq!(is_read.try_recv(), Ok(true));
        assert!(is_woken(&waker));
    }

    #[test]
    fn a_peer_that_hangs_up_half_way_leaves_what_arrived_and_ends_cleanly() {
        let (from, into) = pipe().unwrap();
        let (arrived, arriving) = channel();
        let (read, is_read) = channel();
        let waker = Waker::new().unwrap();
        let source = Source::Pasted(Clipboard::Clipboard);
        let mut peer = File::from(into);

        peer.write_all(b"half").unwrap();
        drop(peer);

        let worker = receive_within(
            from,
            false,
            source,
            arrived,
            waker.clone(),
            SHORT,
            move |is_whole| {
                read.send(is_whole).unwrap();
            },
        );

        worker.join().unwrap();

        assert_eq!(
            arriving.try_recv(),
            Ok(Arrived {
                from: source,
                text: "half".to_owned(),
                files: Vec::new(),
            })
        );
        assert_eq!(is_read.try_recv(), Ok(true));
        assert!(is_woken(&waker));
    }

    #[test]
    fn sending_to_a_peer_that_never_reads_gives_up_instead_of_hanging() {
        let (from, into) = pipe().unwrap();
        let payload: Arc<str> = Arc::from("x".repeat(256 << 10));
        let started = Instant::now();

        let worker = send_within(payload, into, SHORT);

        worker.join().unwrap();
        drop(from);

        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn sending_to_a_peer_that_reads_a_little_and_stops_gives_up_instead_of_hanging() {
        let (from, into) = pipe().unwrap();
        let payload: Arc<str> = Arc::from("x".repeat(256 << 10));
        let mut reader = File::from(from);
        let started = Instant::now();

        let worker = send_within(payload, into, SHORT);
        let mut tiny = [0_u8; 64];

        let _ = reader.read(&mut tiny);

        worker.join().unwrap();
        drop(reader);

        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn sending_to_a_peer_that_closes_ends_the_thread() {
        let (from, into) = pipe().unwrap();
        let payload: Arc<str> = Arc::from("x".repeat(256 << 10));

        drop(from);

        let worker = send_within(payload, into, SHORT);

        worker.join().unwrap();
    }
}
