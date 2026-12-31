use std::{
    ffi::OsString,
    mem,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex, MutexGuard};
use vibeterm_core::{CellSize, GridSize, Key, KeyEvent, Modifiers, Stroke};
use vibeterm_pty::{InFront, PaneOrigin, Program, Session};
use vibeterm_ui::{Host, PaneId};
use vibeterm_vt::{Colours, Event, Hidden, LinkSeen, Read, Settings, Terminal, View, pasted};

use crate::{
    crew,
    elsewhere::host_in,
    error::Result,
    flood::{Flood, Rush},
    folders::KnownFolder,
    house::{Address, Environment},
    news::{Asked, News},
};

const PIECE: usize = 1 << 16;
const LONGEST_HOLD: usize = 1 << 15;
const LONGEST_PROMPT: usize = 4096;
const LONGEST_UPDATE: Duration = Duration::from_millis(150);
const LATEST_END: Duration = Duration::from_millis(200);
const FOCUSED: &[u8] = b"\x1b[I";
const UNFOCUSED: &[u8] = b"\x1b[O";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Back,
    On,
}

impl Way {
    pub fn deleted_by(event: &KeyEvent) -> Option<Self> {
        if event.stroke == Stroke::Release || event.modifiers.without_locks() != Modifiers::CONTROL
        {
            return None;
        }

        match event.key {
            Key::Backspace => Some(Self::Back),
            Key::Delete => Some(Self::On),
            _ => None,
        }
    }
}

pub struct Shell {
    pub pane: PaneId,
    pub program: String,
    terminal: Mutex<Terminal>,
    updated: Condvar,
    session: Session,
    started: Instant,
    home: Mutex<Address>,
    asked: Mutex<Option<Asked>>,
    folder_seen: Mutex<Option<PathBuf>>,
    known_folder: Mutex<KnownFolder>,
    front: Mutex<Front>,
    deletes_words_as: Option<Program>,
    has_ended: AtomicBool,
    hides_input: AtomicBool,
    is_led: AtomicBool,
    runs_first: Mutex<Option<String>>,
}

#[derive(Default)]
struct Front {
    group: Option<i32>,
    looked_at: Option<Instant>,
    led_elsewhere_at: Option<Instant>,
    host: Option<Host>,
}

impl Shell {
    pub fn start(
        pane: PaneId,
        program: &Program,
        folder: Option<&Path>,
        environment: Option<&Environment>,
        settings: Settings,
        colours: Colours,
        home: Address,
    ) -> Result<Arc<Self>> {
        let session = Session::start(
            program,
            folder,
            environment.map(|environment| &**environment),
            settings.size,
            settings.cell,
        )?;
        let shell = Arc::new(Self {
            pane,
            program: program
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            terminal: Mutex::new(Terminal::new(settings, colours)),
            updated: Condvar::new(),
            session,
            started: Instant::now(),
            home: Mutex::new(home),
            asked: Mutex::default(),
            folder_seen: Mutex::default(),
            known_folder: Mutex::default(),
            front: Mutex::default(),
            deletes_words_as: Some(program)
                .filter(|program| program.knows_how_to_delete_words())
                .cloned(),
            has_ended: AtomicBool::new(false),
            hides_input: AtomicBool::new(false),
            is_led: AtomicBool::new(false),
            runs_first: Mutex::default(),
        });

        let read = Arc::clone(&shell);

        crew::set_to(move || {
            read.read_all();
            read.has_ended.store(true, Ordering::Release);

            let code = (!read.session.is_hung_up())
                .then(|| read.session.code_it_ended_with(LATEST_END))
                .flatten();

            read.session.bury();
            read.home.lock().herald.tell(News::Ended {
                pane: read.pane,
                code,
            });
        });

        Ok(shell)
    }

    pub fn move_together(shells: &[Arc<Self>], to: &Address, meanwhile: impl FnOnce()) {
        let homes: Vec<MutexGuard<'_, Address>> =
            shells.iter().map(|shell| shell.home.lock()).collect();

        meanwhile();

        for mut home in homes {
            *home = to.clone();
        }
    }

    pub fn terminal(&self) -> MutexGuard<'_, Terminal> {
        self.terminal.lock()
    }

    pub fn has_until_to_write(&self, now: Instant) -> Option<Instant> {
        const LONGEST_WAIT: Duration = Duration::from_millis(120);

        let until = self.started + LONGEST_WAIT;

        (now < until && self.terminal.lock().has_nothing_to_show()).then_some(until)
    }

    pub fn look(
        &self,
        view: &mut View,
        pointed: Option<&LinkSeen>,
        hidden: Option<&Hidden<'_>>,
        may_wait: bool,
    ) -> Option<Instant> {
        let mut terminal = self.terminal.lock();

        if let Some(since) = terminal.synchronized_since() {
            let until = since + LONGEST_UPDATE;

            if Instant::now() < until {
                if !may_wait {
                    return Some(until);
                }

                self.updated.wait_until(&mut terminal, until);
            }
        }

        terminal.look(view, pointed);

        if let Some(hidden) = hidden {
            terminal.look_at_a_prompt(view, hidden);
        }

        None
    }

    pub fn write(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }

        tell_if_unwritten(self.session.write(bytes));
    }

    fn answer(&self, replies: &[u8]) {
        if !replies.is_empty() {
            tell_if_unwritten(self.session.answer(replies));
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

        self.answer(&replies);
    }

    pub fn end_what_was_under_way(&self) {
        let events = {
            let mut terminal = self.terminal.lock();

            terminal.end_what_was_under_way();
            terminal.take_events()
        };

        self.tell(events);
    }

    fn tell(&self, events: Vec<Event>) {
        if events.is_empty() {
            return;
        }

        let pane = self.pane;

        self.home
            .lock()
            .herald
            .tell_many(events.into_iter().map(|event| News::Said { pane, event }));
    }

    pub fn wear(&self, colours: Colours) {
        let mut terminal = self.terminal.lock();

        terminal.wear(colours);

        let replies = terminal.take_replies();

        drop(terminal);
        self.answer(&replies);
    }

    pub fn tell_focus(&self, is_focused: bool) {
        if self.terminal.lock().modes().focus_told {
            self.write(if is_focused { FOCUSED } else { UNFOCUSED });
        }
    }

    pub fn running(&self) -> Option<String> {
        self.session.running()
    }

    pub fn origin(&self) -> PaneOrigin {
        self.session.origin()
    }

    pub fn connection(&self) -> Option<Vec<OsString>> {
        self.session.connection()
    }

    pub fn known_folder(&self) -> Option<PathBuf> {
        self.known_folder.lock().folder.clone()
    }

    pub fn folder_to_keep(&self) -> Option<PathBuf> {
        self.known_folder.lock().here.clone()
    }

    pub fn set_known_folder(&self, known: KnownFolder) -> bool {
        let mut current = self.known_folder.lock();

        let has_changed = *current != known;

        *current = known;
        has_changed
    }

    pub fn clear_known_folder(&self) {
        *self.known_folder.lock() = KnownFolder::default();
    }

    pub fn find_folder(&self, host: &str) -> KnownFolder {
        let told = self.terminal.lock().folder().cloned();
        let leads_elsewhere = self.session.leads_elsewhere();
        let may_lead_elsewhere = leads_elsewhere || vibeterm_pty::is_sandboxed();
        let is_told_of_elsewhere = told
            .as_ref()
            .is_some_and(|folder| !is_here(&folder.host, host));

        let folder = told
            .filter(|_| !leads_elsewhere)
            .filter(|folder| is_here(&folder.host, host) && folder.path.is_dir())
            .map(|folder| folder.path)
            .or_else(|| self.session.folder());
        let here = (!is_told_of_elsewhere && !may_lead_elsewhere)
            .then(|| folder.clone())
            .flatten();

        KnownFolder { folder, here }
    }

    pub fn hang_up(&self) {
        self.session.hang_up();
    }

    pub fn has_ended(&self) -> bool {
        self.has_ended.load(Ordering::Acquire)
    }

    pub fn hides_what_is_typed(&self) -> bool {
        self.session.takes_whole_lines() && self.session.hides_what_is_typed()
    }

    pub fn takes_whole_lines(&self) -> bool {
        self.session.takes_whole_lines()
    }

    pub fn is_led_elsewhere(&self) -> bool {
        self.is_led.load(Ordering::Acquire)
    }

    fn read_all(&self) {
        let mut bytes = vec![0; PIECE];
        let mut rush = Rush::default();
        let mut has_help = false;
        let mut check_after_line: u8 = 0;
        let flood = Flood::default();

        thread::scope(|scope| {
            while let Some(length) = self.read_a_piece(&mut bytes) {
                let piece = &bytes[..length];

                if !rush.is_on_after(length) && flood.has_run_dry() {
                    self.look_who_is_in_front(true);
                    self.take(piece);
                    self.look_who_is_in_front(false);

                    if length < LONGEST_PROMPT || self.asked.lock().is_some() {
                        self.look_for_a_prompt();
                        self.look_for_a_folder(piece, &mut check_after_line);
                    }

                    self.look_if_input_is_hidden();
                    self.run_what_waits_for_a_prompt();
                    continue;
                }

                if !mem::replace(&mut has_help, true) {
                    scope.spawn(|| {
                        flood.take_each(|bytes| {
                            for piece in bytes.chunks(LONGEST_HOLD) {
                                if self.session.is_hung_up() {
                                    break;
                                }

                                self.take(piece);
                            }
                        });
                    });
                }

                self.look_who_is_in_front(false);
                self.take_the_prompt(None);
                flood.give(piece);
            }

            if self.session.is_hung_up() {
                flood.cut_short();
            } else {
                flood.end();
            }
        });
    }

    fn look_who_is_in_front(&self, only_if_another: bool) {
        const AGAIN_AFTER: Duration = Duration::from_millis(500);

        let group = self.session.group_in_front();
        let now = Instant::now();
        let mut front = self.front.lock();

        let group_changed = front.group != group;
        let is_known = !group_changed
            && (only_if_another
                || front
                    .looked_at
                    .is_some_and(|looked_at| now - looked_at < AGAIN_AFTER));

        if is_known {
            return;
        }

        front.group = group;
        front.looked_at = Some(now);

        let led_by = self.session.led_by();
        let is_led = led_by.is_some();
        let host = led_by
            .filter(InFront::is_typed_into)
            .and_then(|process| host_in(&process.name, &process.arguments()?));
        let is_on_another = front.host != host;
        let has_come_back = self.is_led.swap(is_led, Ordering::AcqRel) && !is_led;

        if is_led {
            front.led_elsewhere_at = Some(now);
        }

        if is_on_another {
            front.host.clone_from(&host);
        }

        drop(front);

        if has_come_back {
            self.terminal.lock().forget_the_folder();
        }

        if is_on_another {
            self.home.lock().herald.tell(News::IsOn {
                pane: self.pane,
                host,
            });
        }

        if group_changed && self.terminal.lock().folder().is_none() {
            self.home
                .lock()
                .herald
                .tell(News::FolderChanged { pane: self.pane });
        }
    }

    fn may_be_from_elsewhere(&self) -> bool {
        const STILL_SAID_AFTER: Duration = Duration::from_secs(30);

        self.front
            .lock()
            .led_elsewhere_at
            .is_some_and(|led| led.elapsed() < STILL_SAID_AFTER)
            || self.session.may_lead_elsewhere()
    }

    pub fn deletes_a_word_by(&self, way: Way) -> Option<&'static [u8]> {
        let has_keys_of_its_own = {
            let terminal = self.terminal.lock();

            if terminal.is_alternate() || way == Way::On && terminal.is_at_the_end_of_the_line() {
                return None;
            }

            terminal.keyboard_flags() != 0 || terminal.other_keys() != 0
        };

        if self.session.takes_whole_lines() {
            return (way == Way::Back).then_some(b"\x17");
        }

        let is_ours = self
            .deletes_words_as
            .as_ref()
            .is_some_and(|program| self.session.is_still(program));

        if is_ours {
            return Some(match way {
                Way::Back => b"\x1b[127;5u",
                Way::On => b"\x1b[3;5u",
            });
        }

        let takes_keys_itself =
            has_keys_of_its_own || self.session.who_may_ask_for_a_password().is_some();

        if takes_keys_itself && !self.session.has_a_shell_in_front() {
            return None;
        }

        Some(match way {
            Way::Back => b"\x1b\x7f",
            Way::On => b"\x1bd",
        })
    }

    pub fn run_once_prompted(&self, command: String) {
        *self.runs_first.lock() = Some(command);
        self.run_what_waits_for_a_prompt();
    }

    pub fn run(&self, command: &str) {
        let mut bytes = pasted(command, self.terminal.lock().modes());

        bytes.push(b'\r');
        self.write(&bytes);
    }

    fn run_what_waits_for_a_prompt(&self) {
        let mut waiting = self.runs_first.lock();

        if waiting.is_none() || !self.terminal.lock().has_been_prompted() {
            return;
        }

        let command = waiting.take();

        drop(waiting);

        if let Some(command) = command {
            self.run(&command);
        }
    }

    pub fn show(&self, text: &str) {
        self.take(text.as_bytes());
    }

    fn look_if_input_is_hidden(&self) {
        let hides = self.hides_what_is_typed();

        if self.hides_input.swap(hides, Ordering::AcqRel) != hides {
            self.home.lock().herald.tell(News::HidesInput(self.pane));
        }
    }

    fn look_for_a_folder(&self, piece: &[u8], check_after_line: &mut u8) {
        let (has_osc7, is_another) = {
            let terminal = self.terminal.lock();
            let mut seen = self.folder_seen.lock();
            let now = terminal.folder().map(|folder| &folder.path);

            let is_another = seen.as_ref() != now;

            if is_another {
                *seen = now.cloned();
            }

            (now.is_some(), is_another)
        };

        let should_check = if is_another {
            true
        } else if !has_osc7 {
            if piece.iter().any(|byte| matches!(byte, b'\n' | b'\r')) {
                *check_after_line = 2;
            }

            if *check_after_line > 0 {
                *check_after_line -= 1;
                true
            } else {
                false
            }
        } else {
            false
        };

        if should_check {
            self.home
                .lock()
                .herald
                .tell(News::FolderChanged { pane: self.pane });
        }
    }

    fn look_for_a_prompt(&self) {
        let on_the_line = self.terminal.lock().asked_on_the_line();
        let asked = self.asked.lock().clone();

        let now = match on_the_line {
            None => None,

            Some((line, _)) if asked.as_ref().is_some_and(|asked| asked.line == line) => {
                asked.filter(|_| self.session.hides_what_is_typed())
            }

            Some((line, said)) => self
                .who_asks_for_a_password()
                .map(|by| Asked { by, said, line }),
        };

        self.take_the_prompt(now);
    }

    fn take_the_prompt(&self, now: Option<Asked>) {
        let mut asked = self.asked.lock();

        if *asked != now {
            asked.clone_from(&now);
            self.home.lock().herald.tell(News::Asks {
                pane: self.pane,
                asked: now,
            });
        }
    }

    fn who_asks_for_a_password(&self) -> Option<String> {
        const TRIES: u32 = 5;
        const BETWEEN: Duration = Duration::from_millis(2);

        if self.session.hides_what_is_typed() {
            return self.session.who_may_ask_for_a_password();
        }

        let who = self.session.who_may_ask_for_a_password()?;

        (0..TRIES)
            .any(|_| {
                thread::sleep(BETWEEN);
                self.session.hides_what_is_typed()
            })
            .then_some(who)
    }

    fn read_a_piece(&self, into: &mut [u8]) -> Option<usize> {
        match self.session.read(into) {
            Ok(0) => None,

            Ok(length) => Some(length),

            Err(error) => {
                tracing::warn!(error = &error as &dyn std::error::Error, "a session broke");
                None
            }
        }
    }

    fn take(&self, bytes: &[u8]) {
        let mut left = bytes;

        while !left.is_empty() {
            if self.session.is_hung_up() {
                return;
            }

            let mut terminal = self.terminal.lock();

            let Read { length, job } = terminal.read(left);

            left = &left[length..];

            if let Some(job) = job {
                let done = MutexGuard::unlocked_fair(&mut terminal, || {
                    if job.names_a_file() && self.may_be_from_elsewhere() {
                        job.refused_from_elsewhere()
                    } else {
                        job.done()
                    }
                });

                terminal.take_picture(done);
            }

            let replies = terminal.take_replies();
            let events = terminal.take_events();

            if terminal.synchronized_since().is_none() {
                self.updated.notify_one();
            }

            MutexGuard::unlock_fair(terminal);
            self.answer(&replies);
            self.home.lock().stage.touched(self.pane);
            self.tell(events);
        }
    }
}

fn tell_if_unwritten(written: vibeterm_pty::Result<()>) {
    if let Err(error) = written {
        tracing::debug!(
            error = &error as &dyn std::error::Error,
            "nothing was written"
        );
    }
}

fn is_here(told: &str, host: &str) -> bool {
    told.is_empty() || told == "localhost" || told == host
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        num::NonZeroU32,
        path::{Path, PathBuf},
        process,
        sync::Arc,
        thread,
        time::{Duration, Instant},
    };

    use rustix::process::{Pid, Signal, kill_process};
    use vibeterm_core::{CellSize, GridSize};
    use vibeterm_pty::Program;
    use vibeterm_ui::Pane;
    use vibeterm_vt::{Colours, CursorShape, Settings};

    use super::Shell;
    use crate::{
        house::Address,
        news::{Heard, Herald, News},
        stage::Stage,
    };

    const DEADLINE: Duration = Duration::from_secs(5);

    fn started(script: &str) -> (Arc<Shell>, Heard) {
        let (herald, heard) = Herald::silent();
        let address = Address {
            herald,
            stage: Arc::new(Stage::default()),
        };
        let settings = Settings {
            size: GridSize::CLASSIC,
            cell: CellSize {
                width: NonZeroU32::new(9).unwrap(),
                height: NonZeroU32::new(20).unwrap(),
            },
            scrollback_lines: 1_000,
            cursor: CursorShape::Block,
            cursor_blinks: false,
        };
        let program = Program {
            path: PathBuf::from("/bin/sh"),
            args: vec!["-c".into(), script.into()],
            environment: Vec::new(),
        };

        let shell = Shell::start(
            Pane::new(String::new()).id,
            &program,
            None,
            None,
            settings,
            Colours::default(),
            address,
        )
        .unwrap();

        (shell, heard)
    }

    fn wait_for(within: Duration, mut holds: impl FnMut() -> bool) -> bool {
        let begun = Instant::now();

        while begun.elapsed() < within {
            if holds() {
                return true;
            }

            thread::sleep(Duration::from_millis(10));
        }

        holds()
    }

    fn wait_for_pid(file: &Path) -> Pid {
        let mut pid = None;

        assert!(wait_for(DEADLINE, || {
            let Ok(text) = fs::read_to_string(file) else {
                return false;
            };

            if !text.ends_with('\n') {
                return false;
            }

            pid = text.trim().parse().ok().and_then(Pid::from_raw);
            pid.is_some()
        }));

        pid.unwrap()
    }

    fn wait_for_end(heard: &Heard, within: Duration) -> Option<Option<i32>> {
        let begun = Instant::now();

        loop {
            let left = within.checked_sub(begun.elapsed())?;

            match heard.recv_timeout(left) {
                Some(News::Ended { code, .. }) => return Some(code),
                Some(_) => {}
                None => return None,
            }
        }
    }

    fn threads_of_this_process() -> usize {
        fs::read_to_string("/proc/self/status")
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("Threads:"))
            .and_then(|count| count.trim().parse().ok())
            .unwrap()
    }

    fn open_ptmx_count() -> usize {
        fs::read_dir("/proc/self/fd")
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| {
                fs::read_link(entry.path()).is_ok_and(|target| target == Path::new("/dev/ptmx"))
            })
            .count()
    }

    fn status_of(pid: Pid) -> Option<String> {
        fs::read_to_string(format!("/proc/{}/status", pid.as_raw_nonzero())).ok()
    }

    #[test]
    fn a_silent_deaf_pane_lets_go_of_its_shell_terminal_and_thread_on_hang_up() {
        let threads_before = threads_of_this_process();
        let ptmx_before = open_ptmx_count();
        let pid_file = env::temp_dir().join(format!("vibeterm-silent-{}", process::id()));

        let (shell, heard) = started(&format!(
            "trap '' HUP; echo $$ > {}; exec sleep 30",
            pid_file.display()
        ));
        let pid = wait_for_pid(&pid_file);
        let weak = Arc::downgrade(&shell);

        assert!(open_ptmx_count() > ptmx_before);

        shell.hang_up();
        drop(shell);

        let ended = wait_for_end(&heard, DEADLINE);
        let dropped = wait_for(DEADLINE, || weak.upgrade().is_none());

        let _ = fs::remove_file(&pid_file);

        assert_eq!(ended, Some(None));
        assert!(dropped, "the shell and its terminal were not dropped");
        assert!(wait_for(DEADLINE, || open_ptmx_count() == ptmx_before));

        let status = status_of(pid);

        assert!(
            status
                .as_deref()
                .is_some_and(|text| !text.contains("State:\tZ")),
            "child status was {status:?}"
        );

        let _ = kill_process(pid, Signal::TERM);

        assert!(wait_for(DEADLINE, || status_of(pid).is_none()));
        assert!(wait_for(DEADLINE, || threads_of_this_process() <= threads_before));
    }

    #[test]
    fn a_flooding_deaf_pane_stops_reading_and_lets_go_after_hang_up() {
        let threads_before = threads_of_this_process();
        let ptmx_before = open_ptmx_count();
        let pid_file = env::temp_dir().join(format!("vibeterm-flood-{}", process::id()));

        let (shell, heard) = started(&format!(
            "trap '' HUP; echo $$ > {}; exec yes \"$(printf '\\033[1;31m%0120d\\033[0m' 0)\"",
            pid_file.display()
        ));
        let pid = wait_for_pid(&pid_file);
        let weak = Arc::downgrade(&shell);

        assert!(wait_for(DEADLINE, || threads_of_this_process() >= threads_before + 2));

        shell.hang_up();
        drop(shell);

        let ended = wait_for_end(&heard, DEADLINE);
        let dropped = wait_for(DEADLINE, || weak.upgrade().is_none());

        let _ = fs::remove_file(&pid_file);

        if ended.is_none() || !dropped {
            let _ = kill_process(pid, Signal::KILL);
        }

        assert_eq!(ended, Some(None));
        assert!(dropped, "the shell and its flood helper were not dropped");
        assert!(wait_for(DEADLINE, || open_ptmx_count() == ptmx_before));
        assert!(wait_for(DEADLINE, || status_of(pid).is_none()));
        assert!(wait_for(DEADLINE, || threads_of_this_process() <= threads_before));
    }

    #[test]
    fn an_ordinary_ending_keeps_its_output_and_exit_code() {
        let (shell, heard) = started("printf 'final words\\n'; exit 42");
        let ended = wait_for_end(&heard, DEADLINE);

        assert_eq!(ended, Some(Some(42)));
        assert!(shell.has_ended());

        let first_line: String = shell
            .terminal()
            .grid()
            .row(0)
            .iter()
            .map(|cell| cell.letter)
            .collect();

        assert!(first_line.starts_with("final words"), "{first_line:?}");
    }
}
