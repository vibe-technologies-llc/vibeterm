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
use vibeterm_ui::PaneId;
use vibeterm_vt::{Colours, Event, LinkSeen, Read, Settings, Terminal, View};

use crate::{
    error::Result,
    house::{Address, Environment},
    news::News,
};

const PIECE: usize = 1 << 16;
const LONGEST_UPDATE: Duration = Duration::from_millis(150);
const FOCUSED: &[u8] = b"\x1b[I";
const UNFOCUSED: &[u8] = b"\x1b[O";

pub struct Shell {
    pub pane: PaneId,
    pub program: String,
    terminal: Mutex<Terminal>,
    updated: Condvar,
    session: Session,
    home: Mutex<Address>,
    read: AtomicU64,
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
            home: Mutex::new(home),
            read: AtomicU64::new(0),
        });

        let read = Arc::clone(&shell);

        thread::spawn(move || {
            read.read_all();
            read.home.lock().herald.tell(News::Ended(read.pane));
            read.session.bury();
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

    pub fn bytes_read(&self) -> u64 {
        self.read.load(Ordering::Relaxed)
    }

    pub fn terminal(&self) -> MutexGuard<'_, Terminal> {
        self.terminal.lock()
    }

    pub fn look(
        &self,
        view: &mut View,
        pointed: Option<&LinkSeen>,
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
        None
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

        let home = self.home.lock();

        for event in events {
            home.herald.tell(News::Said {
                pane: self.pane,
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

    fn read_all(&self) {
        let mut bytes = vec![0; PIECE];

        loop {
            match self.session.read(&mut bytes) {
                Ok(0) => return,

                Ok(length) => {
                    self.read.fetch_add(length as u64, Ordering::Relaxed);
                    self.take(&bytes[..length]);
                }

                Err(error) => {
                    tracing::warn!(error = &error as &dyn std::error::Error, "a session broke");
                    return;
                }
            }
        }
    }

    fn take(&self, bytes: &[u8]) {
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
            self.home.lock().stage.touched(self.pane);
            self.tell(events);
        }
    }
}
