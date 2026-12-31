use std::{
    env,
    ffi::{OsStr, OsString},
    fs, io,
    io::{Read, Write},
    mem,
    os::fd::{AsFd, BorrowedFd, OwnedFd},
    path::{Path, PathBuf},
    process::{Child, ExitStatus},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use parking_lot::Mutex;
use pty_process::{
    Size,
    blocking::{Command, Pty},
};
use rustix::{
    event::{EventfdFlags, PollFd, PollFlags, Timespec, eventfd, poll},
    io::{Errno, ioctl_fionbio},
    process::{Pid, PidfdFlags, Signal, kill_process_group, pidfd_open},
    termios::tcgetpgrp,
};
use vibeterm_core::{CellSize, GridSize};

use crate::{
    Error, Result,
    front::process_file,
    origin::{PaneOrigin, inside_marker, read_process_stat, tty_info},
    reap,
    sandbox::{is_sandboxed, start_on_the_host},
    signals,
};

const SHELL_VARIABLE: &str = "SHELL";
const SHELL_UNLESS_SAID: &str = "/bin/sh";
const SPOKEN: [(&str, &str); 5] = [
    ("TERM", "xterm-256color"),
    ("COLORTERM", "truecolor"),
    ("TERM_PROGRAM", "vibeterm"),
    ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
    ("TERM_FEATURES", "T3CwLrMUBFGsGoSyHNoSxP"),
];

const TOLD_AT_THE_START: [&str; 2] = ["XDG_ACTIVATION_TOKEN", "DESKTOP_STARTUP_ID"];
pub const NO_DEVICE_SELECT: (&str, &str) = ("NODEVICE_SELECT", "vibeterm");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub path: PathBuf,
    pub args: Vec<OsString>,
    pub environment: Vec<(OsString, OsString)>,
}

impl Program {
    pub fn shell_of_this_person(environment: Option<&[(OsString, OsString)]>) -> Self {
        let said = match environment {
            Some(environment) => environment
                .iter()
                .find(|(name, _)| name == SHELL_VARIABLE)
                .map(|(_, shell)| shell.clone()),
            None => env::var_os(SHELL_VARIABLE),
        };

        Self::shell(
            said.filter(|shell| !shell.is_empty())
                .map_or_else(|| PathBuf::from(SHELL_UNLESS_SAID), PathBuf::from),
        )
    }

    pub fn shell(path: PathBuf) -> Self {
        Self {
            path,
            args: Vec::new(),
            environment: Vec::new(),
        }
    }
}

enum Kept {
    Live(Child),
    Ended(ExitStatus),
    Left,
}

pub struct Session {
    pty: Pty,
    leader: Pid,
    origin: PaneOrigin,
    child: Mutex<Kept>,
    exited: Arc<OwnedFd>,
    woken: OwnedFd,
    unwritten: Mutex<Vec<u8>>,
    is_hung_up: AtomicBool,
}

pub fn told_to_us_alone(device_select: Option<&OsStr>) -> impl Iterator<Item = &'static str> {
    let (name, ours) = NO_DEVICE_SELECT;

    TOLD_AT_THE_START
        .into_iter()
        .chain((device_select == Some(OsStr::new(ours))).then_some(name))
}

impl Session {
    pub fn start(
        program: &Program,
        folder: Option<&Path>,
        environment: Option<&[(OsString, OsString)]>,
        grid: GridSize,
        cell: CellSize,
    ) -> Result<Self> {
        let (pty, terminal) =
            pty_process::blocking::open().map_err(|source| Error::Open { source })?;

        pty.resize(told(grid, cell))
            .map_err(|source| Error::Resize { source })?;

        let folder = folder.filter(|folder| folder.is_dir());
        let (tty_nr, tty_path) = tty_info(terminal.as_fd());
        let marker = inside_marker();

        if is_sandboxed() {
            let mut spoken = SPOKEN.to_vec();

            spoken.push(marker);

            let child =
                start_on_the_host(program, folder, &spoken, &terminal).map_err(|source| {
                    Error::Start {
                        program: program.path.clone(),
                        source: source.into(),
                    }
                })?;

            return Self::with(pty, child, tty_nr, tty_path);
        }

        let mut command = Command::new(&program.path).args(&program.args);

        if let Some(environment) = environment {
            command = command
                .env_clear()
                .envs(environment.iter().map(|(name, value)| (name, value)));
        }

        command = command.envs(SPOKEN).env(marker.0, marker.1).envs(
            program
                .environment
                .iter()
                .map(|(name, value)| (name, value)),
        );

        for name in told_to_us_alone(env::var_os(NO_DEVICE_SELECT.0).as_deref()) {
            command = command.env_remove(name);
        }

        if let Some(folder) = folder {
            command = command.current_dir(folder);
        }

        signals::give_none_ignored();

        let child = command.spawn(terminal).map_err(|source| Error::Start {
            program: program.path.clone(),
            source,
        })?;

        Self::with(pty, child, tty_nr, tty_path)
    }

    fn with(pty: Pty, child: Child, tty_nr: u64, tty_path: Option<PathBuf>) -> Result<Self> {
        let leader = Pid::from_child(&child);
        let stat = read_process_stat(leader);
        let origin = PaneOrigin {
            leader,
            leader_start_time: stat.map(|stat| stat.start_time),
            session_id: stat.map_or_else(|| leader.as_raw_nonzero().get(), |stat| stat.session_id),
            tty_nr,
            tty_path,
        };
        let watch_error = |error: Errno| Error::Watch {
            source: error.into(),
        };

        ioctl_fionbio(&pty, true).map_err(watch_error)?;

        Ok(Self {
            pty,
            leader,
            origin,
            child: Mutex::new(Kept::Live(child)),
            exited: Arc::new(pidfd_open(leader, PidfdFlags::empty()).map_err(watch_error)?),
            woken: eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)
                .map_err(watch_error)?,
            unwritten: Mutex::new(Vec::new()),
            is_hung_up: AtomicBool::new(false),
        })
    }

    pub fn origin(&self) -> PaneOrigin {
        self.origin.clone()
    }

    pub fn resize(&self, grid: GridSize, cell: CellSize) -> Result<()> {
        self.pty
            .resize(told(grid, cell))
            .map_err(|source| Error::Resize { source })
    }

    pub fn is_hung_up(&self) -> bool {
        self.is_hung_up.load(Ordering::Acquire)
    }

    pub fn read(&self, into: &mut [u8]) -> Result<usize> {
        loop {
            if self.is_hung_up() {
                return Ok(0);
            }

            match (&self.pty).read(into) {
                Ok(length) => return Ok(length),
                Err(error) if is_the_end(&error) => return Ok(0),
                Err(error) if is_not_yet(&error) => {}
                Err(source) => return Err(Error::Read { source }),
            }

            if self.is_hung_up() {
                return Ok(0);
            }

            if !self.wait_for_more()? {
                if self.is_hung_up() {
                    return Ok(0);
                }

                return match (&self.pty).read(into) {
                    Ok(length) => Ok(length),
                    Err(_) => Ok(0),
                };
            }
        }
    }

    fn wait_for_more(&self) -> Result<bool> {
        let has_unwritten = !self.unwritten.lock().is_empty();
        let wanted = if has_unwritten {
            PollFlags::IN | PollFlags::OUT
        } else {
            PollFlags::IN
        };
        let mut watched = [
            PollFd::new(&self.pty, wanted),
            PollFd::new(&self.woken, PollFlags::IN),
            PollFd::new(&*self.exited, PollFlags::IN),
        ];

        match poll(&mut watched, None) {
            Ok(_) | Err(Errno::INTR) => {}

            Err(error) => {
                return Err(Error::Read {
                    source: error.into(),
                });
            }
        }

        let [pty, woken, exited] = watched.map(|watched| watched.revents());

        if !woken.is_empty() {
            let _ = rustix::io::read(&self.woken, &mut [0_u8; 8]);
        }

        if self.is_hung_up() {
            return Ok(false);
        }

        if pty.contains(PollFlags::OUT) {
            self.write_what_is_left()?;
        }

        Ok(exited.is_empty() || pty.contains(PollFlags::IN))
    }

    pub fn write(&self, bytes: &[u8]) -> Result<()> {
        let mut unwritten = self.unwritten.lock();

        unwritten.extend_from_slice(bytes);
        self.write_from(&mut unwritten)?;

        if !unwritten.is_empty() {
            self.wake();
        }

        Ok(())
    }

    pub fn answer(&self, replies: &[u8]) -> Result<()> {
        const MOST_UNREAD: usize = 1 << 20;

        if self.unwritten.lock().len() > MOST_UNREAD {
            return Ok(());
        }

        self.write(replies)
    }

    fn write_what_is_left(&self) -> Result<()> {
        self.write_from(&mut self.unwritten.lock())
    }

    fn write_from(&self, unwritten: &mut Vec<u8>) -> Result<()> {
        let mut written = 0;

        let result = loop {
            if written == unwritten.len() {
                break Ok(());
            }

            match (&self.pty).write(&unwritten[written..]) {
                Ok(length) => written += length,
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) if is_not_yet(&error) => break Ok(()),

                Err(source) => {
                    written = unwritten.len();
                    break Err(Error::Write { source });
                }
            }
        };

        unwritten.drain(..written);
        result
    }

    pub(crate) fn leader(&self) -> Pid {
        self.leader
    }

    pub(crate) fn terminal(&self) -> BorrowedFd<'_> {
        self.pty.as_fd()
    }

    pub fn running(&self) -> Option<String> {
        let foreground = tcgetpgrp(self.pty.as_fd()).ok()?;

        if foreground == self.leader {
            return None;
        }

        match fs::read_to_string(process_file(foreground, "comm")) {
            Ok(name) => Some(name.trim().to_owned()),
            Err(_) => self.all_in_front().into_iter().next().map(|one| one.name),
        }
    }

    pub fn folder(&self) -> Option<PathBuf> {
        if is_sandboxed() {
            return None;
        }

        let foreground = tcgetpgrp(self.pty.as_fd()).unwrap_or(self.leader);

        [foreground, self.leader]
            .into_iter()
            .find_map(|process| fs::read_link(process_file(process, "cwd")).ok())
            .filter(|folder| folder.is_dir())
    }

    pub fn hang_up(&self) {
        self.is_hung_up.store(true, Ordering::Release);

        let foreground = tcgetpgrp(self.pty.as_fd()).ok();

        for group in [Some(self.leader), foreground].into_iter().flatten() {
            let _ = kill_process_group(group, Signal::HUP);
        }

        self.wake();
    }

    pub fn bury(&self) {
        let left = {
            let mut kept = self.child.lock();

            match mem::replace(&mut *kept, Kept::Left) {
                Kept::Live(mut child) => match child.try_wait() {
                    Ok(Some(status)) => {
                        *kept = Kept::Ended(status);
                        None
                    }

                    Ok(None) => Some(child),
                    Err(_) => None,
                },

                Kept::Ended(status) => {
                    *kept = Kept::Ended(status);
                    None
                }

                Kept::Left => None,
            }
        };

        if let Some(child) = left {
            reap::leave(child, Arc::clone(&self.exited));
        }
    }

    pub fn code_it_ended_with(&self, within: Duration) -> Option<i32> {
        match &*self.child.lock() {
            Kept::Ended(status) => return status.code(),
            Kept::Left => return None,
            Kept::Live(_) => {}
        }

        let mut watched = [PollFd::new(&*self.exited, PollFlags::IN)];
        let within = Timespec::try_from(within).ok()?;

        if !matches!(poll(&mut watched, Some(&within)), Ok(1..)) {
            return None;
        }

        let mut kept = self.child.lock();

        let Kept::Live(child) = &mut *kept else {
            return match &*kept {
                Kept::Ended(status) => status.code(),
                Kept::Left | Kept::Live(_) => None,
            };
        };
        let status = child.try_wait().ok()??;

        *kept = Kept::Ended(status);
        status.code()
    }

    fn wake(&self) {
        let _ = rustix::io::write(&self.woken, &1_u64.to_ne_bytes());
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.bury();
    }
}

fn is_the_end(error: &io::Error) -> bool {
    error.raw_os_error() == Some(Errno::IO.raw_os_error())
}

fn is_not_yet(error: &io::Error) -> bool {
    matches!(
        error.kind(),
        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
    )
}

fn told(grid: GridSize, cell: CellSize) -> Size {
    let pixels = grid.in_pixels(cell);
    let clamped = |length| u16::try_from(length).unwrap_or(u16::MAX);

    Size::new_with_pixel(
        grid.rows.get(),
        grid.columns.get(),
        clamped(pixels.width),
        clamped(pixels.height),
    )
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsStr,
        fs,
        num::NonZeroU32,
        path::PathBuf,
        thread,
        time::{Duration, Instant},
    };

    use rustix::process::{Pid, Signal, kill_process};
    use vibeterm_core::{CellSize, GridSize};

    use super::{NO_DEVICE_SELECT, Program, Session, told_to_us_alone};
    use crate::{Error, front::process_file};

    const CELL: CellSize = CellSize {
        width: NonZeroU32::new(9).unwrap(),
        height: NonZeroU32::new(20).unwrap(),
    };

    fn program_of(script: &str) -> Program {
        Program {
            path: PathBuf::from("/bin/sh"),
            args: vec!["-c".into(), script.into()],
            environment: Vec::new(),
        }
    }

    fn started(script: &str) -> Session {
        Session::start(&program_of(script), None, None, GridSize::CLASSIC, CELL).unwrap()
    }

    fn all_it_wrote(session: &Session) -> String {
        let mut written = Vec::new();
        let mut buffer = [0; 256];

        loop {
            match session.read(&mut buffer).unwrap() {
                0 => return String::from_utf8(written).unwrap(),
                length => written.extend_from_slice(&buffer[..length]),
            }
        }
    }

    #[test]
    fn a_child_is_not_told_what_we_told_ourselves_but_what_the_person_did() {
        let name = NO_DEVICE_SELECT.0;
        let withheld =
            |value: Option<&str>| told_to_us_alone(value.map(OsStr::new)).any(|told| told == name);

        assert!(withheld(Some(NO_DEVICE_SELECT.1)));
        assert!(!withheld(Some("1")));
        assert!(!withheld(None));
    }

    #[test]
    fn a_program_is_told_the_size_and_what_it_runs_in() {
        let session = started("stty size; echo $TERM $COLORTERM $TERM_PROGRAM");

        assert_eq!(
            all_it_wrote(&session),
            "24 80\r\nxterm-256color truecolor vibeterm\r\n"
        );
    }

    #[test]
    fn what_is_typed_reaches_the_program() {
        let session = started("stty -echo; echo ready; read word; echo got $word");
        let mut greeting = [0; 7];
        let mut read = 0;

        while read < greeting.len() {
            read += session.read(&mut greeting[read..]).unwrap();
        }

        session.write(b"mauve\n").unwrap();

        assert_eq!(&greeting, b"ready\r\n");
        assert_eq!(all_it_wrote(&session), "got mauve\r\n");
    }

    #[test]
    fn a_program_that_is_not_there_is_named() {
        let nowhere = Program::shell(PathBuf::from("/nowhere/shell"));

        assert!(matches!(
            Session::start(&nowhere, None, None, GridSize::CLASSIC, CELL).map(|_| ()),
            Err(Error::Start { program, .. }) if program == nowhere.path
        ));
    }

    #[test]
    fn more_than_a_program_reads_is_kept_and_holds_no_one() {
        let session = started("stty raw -echo; echo ready; sleep 0.3; head -c 300000 | wc -c");
        let mut greeting = [0; 6];
        let mut read = 0;

        while read < greeting.len() {
            read += session.read(&mut greeting[read..]).unwrap();
        }

        let begun = Instant::now();

        session.write(&[b'x'; 300_000]).unwrap();

        assert!(begun.elapsed() < Duration::from_millis(200));
        assert_eq!(all_it_wrote(&session).trim(), "300000");
    }

    #[test]
    fn a_session_ends_with_its_shell_though_something_else_holds_the_terminal() {
        let session = started("sleep 30 & echo gone");
        let begun = Instant::now();

        assert_eq!(all_it_wrote(&session), "gone\r\n");
        assert!(begun.elapsed() < Duration::from_secs(10));

        session.hang_up();
        session.bury();
    }

    #[test]
    fn a_child_is_interrupted_though_vibeterm_was_started_deaf_to_it() {
        let session = started("trap 'echo heard; exit' INT; kill -INT $$; echo deaf");

        assert_eq!(all_it_wrote(&session), "heard\r\n");
    }

    #[test]
    fn the_shell_that_was_started_is_told_from_what_it_runs() {
        let first = started("echo ready; read word");
        let mut greeting = [0; 5];

        first.read(&mut greeting).unwrap();

        assert!(first.has_a_shell_in_front());
        assert!(first.is_still(&program_of("echo ready; read word")));
        assert!(!first.is_still(&program_of("echo another")));
        assert!(first.takes_whole_lines());

        first.write(b"\n").unwrap();
        all_it_wrote(&first);

        let other = started("set -m; sleep 5");
        let begun = Instant::now();

        while other.has_a_shell_in_front() && begun.elapsed() < Duration::from_secs(4) {
            std::thread::yield_now();
        }

        assert!(!other.has_a_shell_in_front());

        other.hang_up();
        other.bury();
    }

    #[test]
    fn every_stage_of_a_pipeline_is_in_front_though_the_first_has_ended() {
        let session = started("set -m; true | sleep 5");
        let begun = Instant::now();
        let is_seen = || {
            let names = session.all_in_front().into_iter().map(|one| one.name);

            session.running().as_deref() == Some("sleep") && names.eq(["sleep".to_owned()])
        };

        while !is_seen() && begun.elapsed() < Duration::from_secs(4) {
            std::thread::yield_now();
        }

        assert!(is_seen());

        session.hang_up();
        session.bury();
    }

    #[test]
    fn answers_no_one_reads_are_given_up_and_what_is_typed_is_not() {
        let session = started("stty raw -echo; echo ready; sleep 5");
        let mut greeting = [0; 5];

        session.read(&mut greeting).unwrap();

        for _ in 0..64 {
            session.answer(&[b'x'; 1 << 16]).unwrap();
        }

        let kept = session.unwritten.lock().len();

        assert!((1 << 20..3 << 20).contains(&kept), "{kept}");

        session.write(b"typed").unwrap();

        assert_eq!(session.unwritten.lock().len(), kept + 5);

        session.hang_up();
        session.bury();
    }

    #[test]
    fn a_program_that_only_calls_itself_sudo_is_not_who_asks_for_a_password() {
        let session = started(
            "set -m; mkdir -p /tmp/vibeterm-$$; ln -s /bin/sh /tmp/vibeterm-$$/sudo; \
             /tmp/vibeterm-$$/sudo -c 'stty -echo; echo ready; read word'; \
             rm -r /tmp/vibeterm-$$",
        );
        let mut greeting = [0; 7];
        let mut read = 0;

        while read < greeting.len() {
            read += session.read(&mut greeting[read..]).unwrap();
        }

        let in_front = session.all_in_front();

        assert!(session.hides_what_is_typed());
        assert_eq!(in_front[0].name, "sudo");
        assert_eq!(in_front[0].arguments().unwrap()[1], "-c");
        assert_eq!(session.who_may_ask_for_a_password(), None);
        assert!(!session.leads_elsewhere());

        session.write(b"\n").unwrap();
        all_it_wrote(&session);
    }

    #[test]
    fn a_program_that_leads_elsewhere_is_followed_through_a_script_and_another_session() {
        let folder = std::env::temp_dir().join(format!("vibeterm-led-{}", std::process::id()));
        let far = folder.join("ssh");

        std::fs::create_dir_all(&folder).unwrap();
        std::os::unix::fs::symlink("/bin/sleep", &far).unwrap();

        let session = started(&format!(
            "echo ready; setsid -w {} 5; echo over",
            far.display()
        ));
        let begun = Instant::now();
        let mut greeting = [0; 7];

        session.read(&mut greeting).unwrap();

        while !session.leads_elsewhere() && begun.elapsed() < Duration::from_secs(4) {
            thread::sleep(Duration::from_millis(5));
        }

        let led_by = session.led_by();

        session.hang_up();
        std::fs::remove_dir_all(&folder).unwrap();

        let led_by = led_by.unwrap();

        assert_eq!(led_by.name, "ssh");
    }

    #[test]
    fn the_code_a_program_ended_with_is_known_once_it_has() {
        let session = started("exit 255");

        all_it_wrote(&session);

        assert_eq!(
            session.code_it_ended_with(Duration::from_secs(5)),
            Some(255)
        );
        assert_eq!(
            started("sleep 9").code_it_ended_with(Duration::from_millis(1)),
            None
        );
    }

    #[test]
    fn what_runs_in_front_is_named_and_a_hang_up_ends_it() {
        let session = started("set -m; cd /tmp; echo ready; sleep 30");
        let mut greeting = [0; 7];

        while session.running().as_deref() != Some("sleep") {
            thread::sleep(Duration::from_millis(5));
        }

        assert_eq!(session.folder(), Some(PathBuf::from("/tmp")));

        session.hang_up();
        session.read(&mut greeting).unwrap();

        while session.read(&mut greeting).unwrap() > 0 {}

        session.bury();
    }

    fn read_greeting(session: &Session, expected: &[u8]) {
        let mut greeting = vec![0; expected.len()];
        let mut read = 0;

        while read < greeting.len() {
            read += session.read(&mut greeting[read..]).unwrap();
        }

        assert_eq!(greeting, expected);
    }

    fn threads_of_this_process() -> usize {
        fs::read_to_string("/proc/self/status")
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("Threads:"))
            .and_then(|count| count.trim().parse().ok())
            .unwrap()
    }

    fn state_of(process: Pid) -> Option<String> {
        fs::read_to_string(process_file(process, "status"))
            .ok()?
            .lines()
            .find_map(|line| line.strip_prefix("State:"))
            .map(|state| state.trim().to_owned())
    }

    fn wait_until_gone(process: Pid, within: Duration) -> bool {
        let begun = Instant::now();

        while begun.elapsed() < within {
            if !process_file(process, "status").exists() {
                return true;
            }

            thread::sleep(Duration::from_millis(10));
        }

        !process_file(process, "status").exists()
    }

    #[test]
    fn reading_ends_promptly_after_hang_up_though_a_deaf_program_writes_for_ever() {
        let session = started("trap '' HUP; echo ready; exec yes");
        let leader = session.leader();

        read_greeting(&session, b"ready\r\n");

        let mut buffer = [0; 64];

        assert!(session.read(&mut buffer).unwrap() > 0);

        session.hang_up();

        let after = session.read(&mut buffer).unwrap();

        drop(session);

        assert_eq!(after, 0, "read kept returning bytes after hang_up");
        assert!(wait_until_gone(leader, Duration::from_secs(5)));
    }

    #[test]
    fn a_silent_deaf_child_is_neither_killed_nor_waited_for_and_is_reaped_when_it_ends_later() {
        let session = started("trap '' HUP; echo ready; exec sleep 30");
        let leader = session.leader();

        read_greeting(&session, b"ready\r\n");

        let begun = Instant::now();

        session.hang_up();
        session.bury();
        drop(session);

        assert!(begun.elapsed() < Duration::from_secs(5));

        let state = state_of(leader);

        assert!(
            state
                .as_deref()
                .is_some_and(|state| !state.starts_with('Z')),
            "state was {state:?}"
        );

        let _ = kill_process(leader, Signal::TERM);

        assert!(wait_until_gone(leader, Duration::from_secs(5)));
    }

    #[test]
    fn many_deaf_children_share_one_reaper_thread_that_exits_when_idle() {
        let before = threads_of_this_process();
        let mut leaders = Vec::new();

        for _ in 0..4 {
            let session = started("trap '' HUP; echo ready; exec sleep 30");

            read_greeting(&session, b"ready\r\n");
            leaders.push(session.leader());
            session.hang_up();
            session.bury();
        }

        assert!(threads_of_this_process() <= before + 1);

        for &leader in &leaders {
            let state = state_of(leader);

            assert!(
                state
                    .as_deref()
                    .is_some_and(|state| !state.starts_with('Z')),
                "state was {state:?}"
            );

            let _ = kill_process(leader, Signal::TERM);
        }

        for leader in leaders {
            assert!(wait_until_gone(leader, Duration::from_secs(5)));
        }

        let begun = Instant::now();

        while threads_of_this_process() > before && begun.elapsed() < Duration::from_secs(5) {
            thread::sleep(Duration::from_millis(10));
        }

        assert_eq!(threads_of_this_process(), before);
    }
}
