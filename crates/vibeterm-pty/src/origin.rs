use std::{
    fs::File,
    io::Read,
    mem::MaybeUninit,
    os::{
        fd::{BorrowedFd, OwnedFd},
        unix::{ffi::OsStrExt, net::UnixStream},
    },
    path::PathBuf,
    process,
    sync::OnceLock,
    time::SystemTime,
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{Mode, OFlags, RawDir, fstat, open, openat, readlinkat},
    io::Errno,
    net::sockopt::socket_peercred,
    process::{Pid, PidfdFlags, getuid, pidfd_open},
};

use crate::front::process_file;

const MARKER_NAME: &str = "VIBETERM_INSIDE";
const MARKER_BYTES: usize = 16;
const MOST_STAT_BYTES: u64 = 16 << 10;
const MOST_ENVIRON_BYTES: u64 = 512 << 10;
const MOST_FDS: usize = 4096;
const MOST_ANCESTORS: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaneOrigin {
    pub leader: Pid,
    pub leader_start_time: Option<u64>,
    pub session_id: i32,
    pub tty_nr: u64,
    pub tty_path: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Outside,
    Inside,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ProcessStat {
    pub pid: Pid,
    pub ppid: i32,
    pub session_id: i32,
    pub tty_nr: u64,
    pub start_time: u64,
}

pub fn inside_marker() -> (&'static str, &'static str) {
    static VALUE: OnceLock<String> = OnceLock::new();

    let value = VALUE.get_or_init(|| {
        let mut bytes = [0_u8; MARKER_BYTES];

        if File::open("/dev/urandom")
            .and_then(|mut file| file.read_exact(&mut bytes))
            .is_err()
        {
            let pid = process::id().to_le_bytes();
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
                .to_le_bytes();

            bytes[..4].copy_from_slice(&pid);
            bytes[4..].copy_from_slice(&now[..12]);
        }

        let mut hex = String::with_capacity(MARKER_BYTES * 2);

        for byte in bytes {
            hex.push(hex_digit(byte >> 4));
            hex.push(hex_digit(byte & 0x0f));
        }

        hex
    });

    (MARKER_NAME, value.as_str())
}

pub fn origin_of_peer(stream: &UnixStream, panes: &[PaneOrigin]) -> Origin {
    origin_of_peer_with_marker(stream, panes, inside_marker())
}

pub(crate) fn read_process_stat(pid: Pid) -> Option<ProcessStat> {
    let file = File::open(process_file(pid, "stat")).ok()?;
    let mut text = String::new();

    file.take(MOST_STAT_BYTES).read_to_string(&mut text).ok()?;
    parse_process_stat(&text).filter(|stat| stat.pid == pid)
}

fn origin_of_peer_with_marker(
    stream: &UnixStream,
    panes: &[PaneOrigin],
    marker: (&str, &str),
) -> Origin {
    let Ok(cred) = socket_peercred(stream) else {
        return Origin::Unknown;
    };

    if cred.uid != getuid() {
        return Origin::Unknown;
    }

    let peer = cred.pid;

    let Ok(pidfd) = pidfd_open(peer, PidfdFlags::empty()) else {
        return Origin::Unknown;
    };

    let proc_path = format!("/proc/{}", peer.as_raw_nonzero());
    let Ok(proc_dir) = open(
        proc_path.as_str(),
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    ) else {
        return Origin::Unknown;
    };

    if peer_is_gone(stream, &pidfd) {
        return Origin::Unknown;
    }

    let Ok(dir_stat) = fstat(&proc_dir) else {
        return Origin::Unknown;
    };

    if dir_stat.st_uid != getuid().as_raw() {
        return Origin::Unknown;
    }

    let Some(stat_bytes) = read_bounded_at(&proc_dir, "stat", MOST_STAT_BYTES) else {
        return Origin::Unknown;
    };
    let Ok(stat_text) = std::str::from_utf8(&stat_bytes) else {
        return Origin::Unknown;
    };
    let Some(stat) = parse_process_stat(stat_text).filter(|stat| stat.pid == peer) else {
        return Origin::Unknown;
    };

    if matches_any_pane(&stat, panes) {
        return Origin::Inside;
    }

    match has_pane_fd(&proc_dir, panes) {
        Some(true) => return Origin::Inside,
        Some(false) => {}
        None => return Origin::Unknown,
    }

    let Some(environ) = read_bounded_at(&proc_dir, "environ", MOST_ENVIRON_BYTES) else {
        return Origin::Unknown;
    };

    if has_marker(&environ, marker) {
        return Origin::Inside;
    }

    walk_ancestors(stat, panes)
}

fn peer_is_gone(stream: &UnixStream, pidfd: &OwnedFd) -> bool {
    let mut watched = [
        PollFd::new(stream, PollFlags::HUP | PollFlags::ERR),
        PollFd::new(pidfd, PollFlags::IN),
    ];
    let zero = Timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };

    match poll(&mut watched, Some(&zero)) {
        Ok(_) => {
            let stream_events = watched[0].revents();
            let pid_events = watched[1].revents();

            stream_events.intersects(PollFlags::HUP | PollFlags::ERR)
                || pid_events.contains(PollFlags::IN)
        }

        Err(_) => true,
    }
}

fn read_bounded_at(dir: &OwnedFd, name: &str, limit: u64) -> Option<Vec<u8>> {
    let fd = openat(dir, name, OFlags::RDONLY | OFlags::CLOEXEC, Mode::empty()).ok()?;
    let file = File::from(fd);
    let mut bytes = Vec::new();

    file.take(limit).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn has_pane_fd(proc_dir: &OwnedFd, panes: &[PaneOrigin]) -> Option<bool> {
    let fd_dir = openat(
        proc_dir,
        "fd",
        OFlags::DIRECTORY | OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .ok()?;
    let tty_paths: Vec<&[u8]> = panes
        .iter()
        .filter_map(|pane| {
            pane.tty_path
                .as_ref()
                .map(|path| path.as_os_str().as_bytes())
        })
        .collect();

    if tty_paths.is_empty() {
        return Some(false);
    }

    let mut buffer = [MaybeUninit::uninit(); 4096];

    let mut dir = RawDir::new(&fd_dir, &mut buffer);
    let mut seen = 0;

    while let Some(entry) = dir.next() {
        let entry = entry.ok()?;
        let name = entry.file_name();

        if name == c"." || name == c".." {
            continue;
        }

        seen += 1;

        if seen > MOST_FDS {
            return None;
        }

        match readlinkat(&fd_dir, name, Vec::new()) {
            Ok(target) => {
                if tty_paths.contains(&target.as_bytes()) {
                    return Some(true);
                }
            }

            Err(Errno::NOENT) => continue,
            Err(_) => return None,
        }
    }

    Some(false)
}

fn walk_ancestors(peer: ProcessStat, panes: &[PaneOrigin]) -> Origin {
    let mut visited = Vec::with_capacity(16);

    visited.push(peer.pid);

    let mut child_start = peer.start_time;
    let mut next_ppid = peer.ppid;

    for _ in 0..MOST_ANCESTORS {
        if next_ppid <= 1 {
            return Origin::Outside;
        }

        let Some(parent) = Pid::from_raw(next_ppid) else {
            return Origin::Unknown;
        };

        if visited.contains(&parent) {
            return Origin::Unknown;
        }

        visited.push(parent);

        let Some(ancestor) = read_process_stat(parent) else {
            return Origin::Unknown;
        };

        if ancestor.start_time > child_start {
            return Origin::Unknown;
        }

        if matches_any_pane(&ancestor, panes) {
            return Origin::Inside;
        }

        child_start = ancestor.start_time;
        next_ppid = ancestor.ppid;
    }

    Origin::Unknown
}

fn matches_any_pane(stat: &ProcessStat, panes: &[PaneOrigin]) -> bool {
    panes.iter().any(|pane| {
        let is_leader = pane.leader == stat.pid
            && pane
                .leader_start_time
                .is_none_or(|start_time| start_time == stat.start_time);
        let is_same_session = stat.session_id > 0 && pane.session_id == stat.session_id;
        let is_same_tty = stat.tty_nr != 0 && pane.tty_nr != 0 && pane.tty_nr == stat.tty_nr;

        is_leader || is_same_session || is_same_tty
    })
}

fn has_marker(environ: &[u8], (name, value): (&str, &str)) -> bool {
    let name = name.as_bytes();
    let value = value.as_bytes();

    environ.split(|byte| *byte == 0).any(|entry| {
        entry
            .strip_prefix(name)
            .and_then(|rest| rest.strip_prefix(b"="))
            == Some(value)
    })
}

pub(crate) fn tty_info(terminal: BorrowedFd<'_>) -> (u64, Option<PathBuf>) {
    let tty_nr = fstat(terminal).map_or(0, |stat| stat.st_rdev);
    let tty_path = std::fs::read_link(format!(
        "/proc/self/fd/{}",
        std::os::fd::AsRawFd::as_raw_fd(&terminal)
    ))
    .ok();

    (tty_nr, tty_path)
}

fn parse_process_stat(text: &str) -> Option<ProcessStat> {
    let open_paren = text.find('(')?;
    let close_paren = text.rfind(')')?;

    if close_paren <= open_paren {
        return None;
    }

    let pid_raw: i32 = text[..open_paren].trim().parse().ok()?;
    let pid = Pid::from_raw(pid_raw)?;
    let rest = text.get(close_paren + 1..)?.trim_start();
    let mut fields = rest.split_ascii_whitespace();

    let _state = fields.next()?;
    let ppid: i32 = fields.next()?.parse().ok()?;
    let _pgrp = fields.next()?;
    let session_id: i32 = fields.next()?.parse().ok()?;
    let tty_nr_raw: i32 = fields.next()?.parse().ok()?;
    let start_time: u64 = fields.nth(14)?.parse().ok()?;

    Some(ProcessStat {
        pid,
        ppid,
        session_id,
        tty_nr: u64::from(tty_nr_raw as u32),
        start_time,
    })
}

fn hex_digit(nibble: u8) -> char {
    match nibble {
        0..=9 => (b'0' + nibble) as char,
        10..=15 => (b'a' + (nibble - 10)) as char,
        _ => '0',
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        io::{Read, Write},
        num::NonZeroU32,
        os::unix::net::{UnixListener, UnixStream},
        path::{Path, PathBuf},
        process::{self, Command},
        thread,
        time::Duration,
    };

    use rustix::process::Pid;
    use vibeterm_core::{CellSize, GridSize};

    use super::{
        Origin, PaneOrigin, has_marker, inside_marker, origin_of_peer, origin_of_peer_with_marker,
        parse_process_stat,
    };
    use crate::{Program, Session};

    const CELL: CellSize = CellSize {
        width: NonZeroU32::new(9).unwrap(),
        height: NonZeroU32::new(20).unwrap(),
    };

    fn write_connector(dir: &Path, socket: &Path) -> PathBuf {
        let script = dir.join("connect.py");
        let body = format!(
            "import socket\ns = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)\ns.connect({:?})\ns.recv(1)\n",
            socket.display().to_string()
        );

        fs::write(&script, body).unwrap();
        script
    }

    fn accept_soon(listener: &UnixListener) -> UnixStream {
        listener.set_nonblocking(true).unwrap();

        let begun = std::time::Instant::now();

        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    stream.set_nonblocking(false).unwrap();
                    return stream;
                }

                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    assert!(
                        begun.elapsed() < Duration::from_secs(5),
                        "child never connected"
                    );

                    thread::sleep(Duration::from_millis(10));
                }

                Err(error) => panic!("accept failed: {error}"),
            }
        }
    }

    fn run_in_pane_and_check(script: &str, marker: (&str, &str)) -> Origin {
        let dir = env::temp_dir().join(format!(
            "vibeterm-origin-{}-{}",
            process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));

        fs::create_dir_all(&dir).unwrap();

        let socket = dir.join("peer.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let connector = write_connector(&dir, &socket);

        let full_script = script.replace("{CONNECT}", &format!("python3 {}", connector.display()));
        let program = Program {
            path: PathBuf::from("/bin/sh"),
            args: vec!["-c".into(), full_script.into()],
            environment: Vec::new(),
        };
        let session = Session::start(&program, None, None, GridSize::CLASSIC, CELL).unwrap();
        let panes = vec![session.origin()];

        let mut stream = accept_soon(&listener);

        let origin = origin_of_peer_with_marker(&stream, &panes, marker);

        let _ = stream.write_all(b"x");

        drop(stream);
        session.hang_up();
        session.bury();

        let _ = fs::remove_dir_all(&dir);

        origin
    }

    #[test]
    fn stat_lines_with_spaces_and_parens_in_comm_parse_cleanly() {
        let line = "4242 (my (weird) proc) S 100 4242 100 34816 100 4194304 0 0 0 0 0 0 0 0 20 0 1 0 987654 0 0\n";
        let stat = parse_process_stat(line).unwrap();

        assert_eq!(stat.pid, Pid::from_raw(4242).unwrap());
        assert_eq!(stat.ppid, 100);
        assert_eq!(stat.session_id, 100);
        assert_eq!(stat.tty_nr, 34816);
        assert_eq!(stat.start_time, 987654);

        assert_eq!(parse_process_stat("bad"), None);
        assert_eq!(parse_process_stat("1 (x) S 0"), None);
    }

    #[test]
    fn marker_matching_checks_exact_name_and_value() {
        let environ = b"PATH=/bin\0VIBETERM_INSIDE=abc123\0HOME=/tmp\0";

        assert!(has_marker(environ, ("VIBETERM_INSIDE", "abc123")));
        assert!(!has_marker(environ, ("VIBETERM_INSIDE", "abc12")));
        assert!(!has_marker(environ, ("VIBETERM_INSIDE", "abc1234")));
        assert!(!has_marker(environ, ("OTHER", "abc123")));
    }

    #[test]
    fn a_process_outside_any_pane_is_allowed() {
        let dir = env::temp_dir().join(format!("vibeterm-origin-outside-{}", process::id()));

        let _ = fs::remove_dir_all(&dir);

        fs::create_dir_all(&dir).unwrap();

        let socket = dir.join("peer.sock");
        let listener = UnixListener::bind(&socket).unwrap();
        let connector = write_connector(&dir, &socket);
        let session = Session::start(
            &Program {
                path: PathBuf::from("/bin/sh"),
                args: vec!["-c".into(), "sleep 10".into()],
                environment: Vec::new(),
            },
            None,
            None,
            GridSize::CLASSIC,
            CELL,
        )
        .unwrap();
        let panes = vec![session.origin()];

        let mut outside = Command::new("python3")
            .arg(&connector)
            .env_remove(inside_marker().0)
            .spawn()
            .unwrap();

        let mut stream = accept_soon(&listener);

        let origin = origin_of_peer(&stream, &panes);

        let _ = stream.write_all(b"x");

        drop(stream);

        let _ = outside.wait();

        session.hang_up();
        session.bury();
        fs::remove_dir_all(&dir).unwrap();

        assert_eq!(origin, Origin::Outside);
    }

    #[test]
    fn a_direct_child_of_a_pane_is_refused() {
        let origin = run_in_pane_and_check("exec {CONNECT}", ("VIBETERM_INSIDE", "unused"));

        assert_eq!(origin, Origin::Inside);
    }

    #[test]
    fn a_grandchild_of_a_pane_is_refused_even_without_the_marker() {
        let origin = run_in_pane_and_check(
            "unset VIBETERM_INSIDE; /bin/sh -c '{CONNECT}'",
            inside_marker(),
        );

        assert_eq!(origin, Origin::Inside);
    }

    #[test]
    fn a_process_after_setsid_is_refused() {
        let without_marker = run_in_pane_and_check(
            "unset VIBETERM_INSIDE; setsid -w /bin/sh -c '{CONNECT} </dev/null >/dev/null 2>&1'",
            inside_marker(),
        );
        let detached_with_marker = run_in_pane_and_check(
            "setsid -f /bin/sh -c '{CONNECT} </dev/null >/dev/null 2>&1'; sleep 2",
            inside_marker(),
        );

        assert_eq!(without_marker, Origin::Inside);
        assert_eq!(detached_with_marker, Origin::Inside);
    }

    #[test]
    fn a_process_reparented_by_a_double_fork_is_refused() {
        let dir = env::temp_dir().join(format!("vibeterm-origin-dfork-{}", process::id()));

        let _ = fs::remove_dir_all(&dir);

        fs::create_dir_all(&dir).unwrap();

        let socket = dir.join("peer.sock");
        let dfork_py = dir.join("dfork.py");
        let body = format!(
            "import os, socket, time\nif os.fork() > 0:\n    os._exit(0)\nif os.fork() > 0:\n    os._exit(0)\ntime.sleep(0.05)\ns = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)\ns.connect({:?})\ns.recv(1)\n",
            socket.display().to_string()
        );

        fs::write(&dfork_py, body).unwrap();

        let listener = UnixListener::bind(&socket).unwrap();
        let session = Session::start(
            &Program {
                path: PathBuf::from("/bin/sh"),
                args: vec![
                    "-c".into(),
                    format!(
                        "unset VIBETERM_INSIDE; python3 {}; sleep 5",
                        dfork_py.display()
                    )
                    .into(),
                ],
                environment: Vec::new(),
            },
            None,
            None,
            GridSize::CLASSIC,
            CELL,
        )
        .unwrap();
        let panes = vec![session.origin()];

        let mut stream = accept_soon(&listener);

        let peer_pid = rustix::net::sockopt::socket_peercred(&stream).unwrap().pid;
        let peer_stat = super::read_process_stat(peer_pid).unwrap();
        let origin = origin_of_peer(&stream, &panes);

        let _ = stream.write_all(b"x");

        drop(stream);
        session.hang_up();
        session.bury();
        fs::remove_dir_all(&dir).unwrap();

        assert_ne!(peer_stat.ppid, session.leader().as_raw_nonzero().get());
        assert_eq!(origin, Origin::Inside);
    }

    #[test]
    fn a_disconnected_peer_is_refused_as_unknown() {
        let dir = env::temp_dir().join(format!("vibeterm-origin-gone-{}", process::id()));

        let _ = fs::remove_dir_all(&dir);

        fs::create_dir_all(&dir).unwrap();

        let socket = dir.join("peer.sock");
        let listener = UnixListener::bind(&socket).unwrap();

        let client = UnixStream::connect(&socket).unwrap();
        let (server, _) = listener.accept().unwrap();

        drop(client);
        thread::sleep(Duration::from_millis(20));

        let origin = origin_of_peer(&server, &[]);

        drop(server);
        fs::remove_dir_all(&dir).unwrap();

        assert_eq!(origin, Origin::Unknown);
    }

    #[test]
    fn a_pane_origin_carries_its_leader_session_and_terminal() {
        let session = Session::start(
            &Program {
                path: PathBuf::from("/bin/sh"),
                args: vec!["-c".into(), "echo ready; read x".into()],
                environment: Vec::new(),
            },
            None,
            None,
            GridSize::CLASSIC,
            CELL,
        )
        .unwrap();
        let mut greeting = [0; 5];

        let _ = session.read(&mut greeting);

        let origin: PaneOrigin = session.origin();

        assert_eq!(origin.leader, session.leader());
        assert!(origin.leader_start_time.is_some());
        assert_eq!(origin.session_id, session.leader().as_raw_nonzero().get());
        assert_ne!(origin.tty_nr, 0);
        assert!(
            origin
                .tty_path
                .as_ref()
                .is_some_and(|path| path.to_string_lossy().starts_with("/dev/pts/"))
        );

        let _ = session.write(b"\n");
        let mut rest = [0; 64];

        while session.read(&mut rest).unwrap_or(0) > 0 {}
    }

    #[test]
    fn a_child_in_a_pane_receives_the_inside_marker() {
        let (name, expected) = inside_marker();
        let session = Session::start(
            &Program {
                path: PathBuf::from("/bin/sh"),
                args: vec!["-c".into(), format!("printf '%s' \"${name}\"").into()],
                environment: Vec::new(),
            },
            None,
            None,
            GridSize::CLASSIC,
            CELL,
        )
        .unwrap();
        let mut output = Vec::new();
        let mut buffer = [0; 128];

        loop {
            match session.read(&mut buffer).unwrap() {
                0 => break,
                n => output.extend_from_slice(&buffer[..n]),
            }
        }

        assert_eq!(String::from_utf8(output).unwrap(), expected);
    }

    #[test]
    fn read_on_a_pair_verifies_the_test_runner_is_outside_when_no_panes_exist() {
        let (mut a, b) = UnixStream::pair().unwrap();

        let handle = thread::spawn(move || {
            let mut byte = [0; 1];

            let _ = a.read(&mut byte);
        });
        let origin = origin_of_peer(&b, &[]);

        drop(b);
        handle.join().unwrap();

        assert_eq!(origin, Origin::Outside);
    }
}
