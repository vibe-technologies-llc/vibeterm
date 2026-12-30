use std::{ffi::OsStr, path::PathBuf, sync::Arc};

use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};
use vibeterm_ui::{Pane, PaneId, Question, Secret, Side, Tab};
use vibeterm_vt::{Edge, Reach, laid_bare, typed};

use super::{App, Asked, Asking, Connection, NAME, Open};
use crate::{
    opening::{by_the_desktop, started_beside},
    remote::Refusal,
    seeking::Wanted,
    shell::Shell,
    transfer::{Transfer, by_sftp, folder_in_a_title, joined, name_in, told},
};

const COULD_NOT_CONNECT: i32 = 255;
const MOST_STEPS: usize = 4096;

impl App {
    pub(super) fn reach_in(&mut self, shell: &Shell, to: Edge) {
        let terminal = shell.terminal();
        let Some(reach) = terminal.reach(to) else {
            return;
        };

        let bytes = match reach {
            Reach::ByAClick { row, column } => {
                format!("\x1b[<0;{};{}M", column + 1, row + 1).into_bytes()
            }

            Reach::ByKeys { left, right } => {
                let (key, count) = if left > 0 {
                    (Key::Left, left)
                } else {
                    (Key::Right, right)
                };
                let step = typed(
                    &KeyEvent::pressed(key, Modifiers::NONE),
                    terminal.modes(),
                    terminal.keyboard_flags(),
                    terminal.other_keys(),
                );

                step.unwrap_or_default().repeat(count.min(MOST_STEPS))
            }
        };

        drop(terminal);

        if matches!(reach, Reach::ByKeys { .. }) && shell.running().is_some() {
            return;
        }

        self.stage.struck();
        shell.write(&bytes);
    }

    pub(super) fn keep_connected(
        &mut self,
        pane: PaneId,
        shell: Arc<Shell>,
        connection: Option<Connection>,
        folder: Option<PathBuf>,
    ) {
        self.keep(pane, shell, None);

        if let Some(open) = self.open.get_mut(&pane).filter(|_| connection.is_some()) {
            open.connection = connection;
            open.connected_from = folder;
            self.name(pane, String::new());
            self.take_a_host(pane, None);
        }
    }

    pub(super) fn connect_as_here(&mut self, side: Option<Side>) {
        let connection = self.connection_of(self.focused_pane());

        self.connect_to(connection, side);
    }

    pub(super) fn connection_of(&self, pane: PaneId) -> Result<Connection, Refusal> {
        let Open {
            shell, connection, ..
        } = self.open.get(&pane).ok_or(Refusal::NoConnection)?;

        match connection {
            Some(connection) => Ok(connection.clone()),
            None => shell
                .connection()
                .ok_or(Refusal::NoConnection)
                .and_then(|arguments| Connection::as_started(&arguments)),
        }
    }

    pub(super) fn connect_to(
        &mut self,
        connection: Result<Connection, Refusal>,
        side: Option<Side>,
    ) {
        match connection {
            Ok(connection) => self.connect(connection, side),
            Err(refusal) => self.say_what_failed(&refusal),
        }
    }

    pub(super) fn connect(&mut self, connection: Connection, side: Option<Side>) {
        match (connection.program(), side) {
            (Ok(program), Some(side)) => self.split_with(&program, Some(connection), side),

            (Ok(program), None) => {
                self.open_tab_with(&program, Some(connection), None);
            }

            (Err(refusal), _) => self.say_what_failed(&refusal),
        }
    }

    pub(super) fn folder_there(&self, pane: PaneId) -> Option<String> {
        let open = self.open.get(&pane)?;
        let told = open
            .shell
            .terminal()
            .folder()
            .filter(|folder| folder.host != self.host && folder.host != "localhost")
            .filter(|folder| !folder.host.is_empty())
            .and_then(|folder| folder.path.to_str().map(str::to_owned));

        told.or_else(|| {
            let title = &self.tabs.pane(pane)?.title;

            folder_in_a_title(title, &self.host).map(str::to_owned)
        })
    }

    pub(super) fn ask_to_send(&mut self, files: Vec<PathBuf>) -> bool {
        let pane = self.focused_pane();

        if files.is_empty() || self.question.is_some() {
            return false;
        }

        let Ok(connection) = self.connection_of(pane) else {
            return false;
        };
        let to = self.folder_there(pane);
        let about = match &to {
            Some(folder) => format!(
                "They go into {}. What has the same name there is replaced.",
                laid_bare(folder)
            ),
            None => "They go into your home folder there. What has the same name is replaced."
                .to_owned(),
        };
        let names: Vec<String> = files
            .iter()
            .map(|file| name_in(&file.to_string_lossy()))
            .collect();

        self.leave_the_menu();
        self.leave_the_palette();

        let question = Question::new(
            format!("Send {} to {connection}?", told(&files)),
            about,
            "Send",
            Asking::Send(connection, Transfer::Send { files, to }),
        )
        .or("Cancel")
        .showing(names.into_iter());

        self.question = Some(if self.is_production(pane).is_some() {
            question.unless_sure()
        } else {
            question
        });
        self.is_stale = true;
        self.is_urgent = true;
        true
    }

    pub(super) fn fetch(&mut self, path: &str) {
        let pane = self.focused_pane();

        match self.connection_of(pane) {
            Ok(connection) => {
                let path = joined(self.folder_there(pane).as_deref(), path);

                self.fetch_from(connection, path, None);
            }

            Err(refusal) => self.say_what_failed(&refusal),
        }
    }

    fn fetch_from(&self, connection: Connection, path: String, again: Option<PaneId>) {
        let taken = self
            .open
            .iter()
            .filter(|(pane, _)| Some(**pane) != again)
            .filter_map(|(_, open)| match &open.transfer {
                Some(Transfer::Fetch { into, .. }) => Some(into.clone()),
                _ => None,
            })
            .collect();

        self.seeker.ask(Wanted::PlaceToFetch {
            connection,
            path,
            taken,
            again,
        });
    }

    pub(super) fn browse_there(&mut self) {
        let pane = self.focused_pane();

        match self.connection_of(pane) {
            Ok(connection) => {
                let address = connection.address_to_browse(self.folder_there(pane).as_deref());

                started_beside(&by_the_desktop(OsStr::new(&address)), None);
            }

            Err(refusal) => self.say_what_failed(&refusal),
        }
    }

    pub(super) fn open_sftp_there(&mut self) {
        let pane = self.focused_pane();
        let started = self
            .connection_of(pane)
            .and_then(|connection| by_sftp(&connection, self.folder_there(pane).as_deref()));

        match started {
            Ok(program) => {
                self.open_tab_with(&program, None, None);
            }

            Err(refusal) => self.say_what_failed(&refusal),
        }
    }

    pub(super) fn transfer(&mut self, connection: Connection, transfer: Transfer) {
        let program = match transfer.program(&connection) {
            Ok(program) => program,

            Err(refusal) => {
                self.say_what_failed(&refusal);
                return;
            }
        };
        let tab = Tab::of(Pane::new(NAME.to_owned()));
        let pane = tab.focused();
        let place = self.tabs.focused_place() + 1;

        match self.started(pane, &program, None) {
            Ok(shell) => {
                self.tabs.insert(tab, place);
                self.keep_connected(pane, shell, Some(connection), None);
                self.keep_the_transfer(pane, Some(transfer));
                self.lay_out();
                self.is_stale = true;
            }

            Err(error) => self.say_what_failed(&error),
        }
    }

    fn keep_the_transfer(&mut self, pane: PaneId, transfer: Option<Transfer>) {
        let Some(open) = self.open.get_mut(&pane).filter(|_| transfer.is_some()) else {
            return;
        };

        open.transfer = transfer;

        let title = open.transfer.as_ref().map(Transfer::title);

        self.name(pane, title.unwrap_or_default());
    }

    pub(super) fn show_a_transfer_that_asks(&mut self, pane: PaneId) {
        let asks = self
            .open
            .get(&pane)
            .is_some_and(|open| open.transfer.is_some() && open.shell.hides_what_is_typed());

        if asks {
            self.focus_pane(pane);
        }
    }

    pub(super) fn take_an_end(&mut self, pane: PaneId, code: Option<i32>) {
        let lost = self
            .open
            .get_mut(&pane)
            .filter(|open| match &open.transfer {
                Some(_) => code != Some(0),
                None => open.connection.is_some() && code == Some(COULD_NOT_CONNECT),
            });

        let Some(open) = lost else {
            let done = self
                .open
                .get(&pane)
                .and_then(|open| Some(open.transfer.as_ref()?.done(open.connection.as_ref()?)));

            self.end_the_pane(pane);

            if let Some(done) = done {
                self.say(&done);
            }

            return;
        };

        open.is_lost = true;
        open.secret = None;

        if let Some(connection) = &open.connection {
            let what = match &open.transfer {
                Some(transfer) => transfer.failed(connection),
                None => format!("The connection to {connection} ended."),
            };
            let to_the_main_screen = if open.shell.terminal().is_alternate() {
                "\x1b[?1049l"
            } else {
                ""
            };

            open.shell.show(&format!(
                "{to_the_main_screen}\x1b[!p\r\n\x1b[1m{what}\x1b[0m \
                 Enter tries again, Escape closes.\r\n"
            ));
        }

        self.is_stale = true;
    }

    pub(super) fn answer_a_lost_connection(&mut self, event: &KeyEvent) -> bool {
        let pane = self.focused_pane();
        let Some(open) = self.open.get(&pane).filter(|open| open.is_lost) else {
            return false;
        };

        if event.stroke != Stroke::Press {
            return true;
        }

        match event.key {
            Key::Escape => self.end_the_pane(pane),

            Key::Enter => {
                let transfer = open.transfer.clone();

                match (open.connection.clone(), transfer) {
                    (Some(connection), Some(Transfer::Fetch { path, .. })) => {
                        self.fetch_from(connection, path, Some(pane));
                    }

                    (_, transfer) => self.start_again(pane, transfer),
                }
            }

            _ => {}
        }

        true
    }

    pub(super) fn start_again(&mut self, pane: PaneId, transfer: Option<Transfer>) {
        let Some(open) = self.open.get(&pane).filter(|open| open.is_lost) else {
            return;
        };

        let connection = open.connection.clone();
        let folder = open.connected_from.clone();
        let started = connection
            .as_ref()
            .ok_or(Refusal::NoConnection)
            .and_then(|connection| match &transfer {
                Some(transfer) => transfer.program(connection),
                None => connection.program(),
            })
            .map(|program| self.started(pane, &program, folder.clone()));

        match started {
            Ok(Ok(shell)) => {
                self.keep_connected(pane, shell, connection, folder);
                self.keep_the_transfer(pane, transfer);
            }

            Ok(Err(error)) => self.say_what_failed(&error),
            Err(refusal) => self.say_what_failed(&refusal),
        }
    }

    pub(super) fn take_a_secrets_prompt(&mut self, pane: PaneId, asked: Option<Asked>) {
        let has_caps_lock = self.held.has(Modifiers::CAPS_LOCK);

        if let Some(open) = self.open.get_mut(&pane) {
            open.secret = asked.map(|Asked { by, said, line }| Secret {
                asked: Secret::named(&said, &by),
                line,
                letters: 0,
                has_caps_lock,
            });
            self.is_stale = true;
            self.is_urgent |= pane == self.focused_pane();
        }
    }

    fn secret_typed(&mut self) -> Option<&mut Secret> {
        self.open.get_mut(&self.focused_pane())?.secret.as_mut()
    }

    pub(super) fn count_the_secret(&mut self, event: &KeyEvent) {
        if event.stroke == Stroke::Release {
            return;
        }

        let Some(secret) = self.secret_typed() else {
            return;
        };
        let has_control = event.modifiers.has(Modifiers::CONTROL);

        secret.letters = match event.key {
            Key::Backspace => secret.letters.saturating_sub(1),
            Key::Letter('u') if has_control => 0,
            Key::Letter('h') if has_control => secret.letters.saturating_sub(1),
            _ if has_control => secret.letters,
            _ => secret.letters + printed_in(&event.text),
        };
        self.is_stale = true;
        self.is_urgent = true;
    }

    pub(super) fn add_to_the_secret(&mut self, text: &str) {
        if let Some(secret) = self.secret_typed() {
            secret.letters += printed_in(text);
            self.is_stale = true;
        }
    }

    pub(super) fn tell_of_caps_lock(&mut self) {
        let has_caps_lock = self.held.has(Modifiers::CAPS_LOCK);

        if let Some(secret) = self
            .secret_typed()
            .filter(|secret| secret.has_caps_lock != has_caps_lock)
        {
            secret.has_caps_lock = has_caps_lock;
            self.is_stale = true;
        }
    }
}

fn printed_in(text: &str) -> usize {
    text.chars().filter(|letter| !letter.is_control()).count()
}
