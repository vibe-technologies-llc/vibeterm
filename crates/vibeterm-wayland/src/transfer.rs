use std::{
    fs::File,
    io::{self, Read, Write},
    os::fd::{AsFd, OwnedFd},
    sync::{Arc, mpsc::Sender},
    thread,
    time::Duration,
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrived {
    pub from: Source,
    pub text: String,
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
    thread::spawn(move || {
        let mut left = text.as_bytes();
        let mut file = File::from(into);

        while !left.is_empty() && is_ready(&file, PollFlags::OUT) {
            match file.write(&left[..left.len().min(PIECE)]) {
                Ok(written) => left = &left[written..],
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return,
            }
        }
    });
}

pub(crate) fn receive(
    from: OwnedFd,
    are_files: bool,
    source: Source,
    arrived: Sender<Arrived>,
    waker: Waker,
    once_read: impl FnOnce(bool) + Send + 'static,
) {
    thread::spawn(move || {
        let bytes = all_of(from);

        once_read(bytes.is_ok());

        let text = String::from_utf8_lossy(&bytes.unwrap_or_default()).into_owned();
        let text = match source {
            _ if !are_files => text,
            Source::Pasted(_) => paths_in(&text),
            Source::Dropped { .. } => format!("{} ", paths_in(&text)),
        };

        if !text.is_empty() && text != " " {
            let _ = arrived.send(Arrived { from: source, text });
        }

        waker.wake();
    });
}

fn all_of(from: OwnedFd) -> io::Result<Vec<u8>> {
    let mut file = File::from(from);
    let mut bytes = Vec::new();
    let mut piece = vec![0; PIECE];

    loop {
        if !is_ready(&file, PollFlags::IN) {
            return Err(io::ErrorKind::TimedOut.into());
        }

        if bytes.len() > MOST_BYTES {
            return Err(io::ErrorKind::FileTooLarge.into());
        }

        match file.read(&mut piece) {
            Ok(0) => return Ok(bytes),
            Ok(length) => bytes.extend_from_slice(&piece[..length]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
}

fn is_ready(file: &File, wanted: PollFlags) -> bool {
    let longest = Timespec {
        tv_sec: LONGEST_SILENCE.as_secs() as i64,
        tv_nsec: 0,
    };

    poll(
        &mut [PollFd::from_borrowed_fd(file.as_fd(), wanted)],
        Some(&longest),
    )
    .is_ok_and(|ready| ready > 0)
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

    String::from_utf8_lossy(&bytes).into_owned()
}

fn quoted(path: &str) -> String {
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
        sync::{Arc, mpsc::channel},
        time::Duration,
    };

    use super::{Arrived, Source, paths_in, pipe, preferred, receive, send};
    use crate::{Clipboard, Waker};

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
            Arrived { from: source, text }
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
                text: "/a/b ".to_owned()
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
}
