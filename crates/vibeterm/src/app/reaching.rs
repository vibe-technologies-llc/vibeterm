use std::{path::PathBuf, sync::Arc};

use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};
use vibeterm_ui::{PaneId, Secret, Side};
use vibeterm_vt::{Edge, Reach, typed};

use super::{App, Asked, Connection, Open};
use crate::{remote::Refusal, shell::Shell};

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
                self.open_tab_with(&program, Some(connection));
            }

            (Err(refusal), _) => self.say_what_failed(&refusal),
        }
    }

    pub(super) fn take_an_end(&mut self, pane: PaneId, code: Option<i32>) {
        let lost = self
            .open
            .get_mut(&pane)
            .filter(|open| open.connection.is_some() && code == Some(COULD_NOT_CONNECT));

        let Some(open) = lost else {
            self.end_the_pane(pane);
            return;
        };

        open.is_lost = true;
        open.secret = None;

        if let Some(connection) = &open.connection {
            open.shell.show(&format!(
                "\x1b[?1049l\x1b[!p\r\n\x1b[1mThe connection to {connection} ended.\x1b[0m \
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
                let connection = open.connection.clone();
                let folder = open.connected_from.clone();

                let started = connection
                    .as_ref()
                    .ok_or(Refusal::NoConnection)
                    .and_then(Connection::program)
                    .map(|program| self.started(pane, &program, folder.clone()));

                match started {
                    Ok(Ok(shell)) => self.keep_connected(pane, shell, connection, folder),
                    Ok(Err(error)) => self.say_what_failed(&error),
                    Err(refusal) => self.say_what_failed(&refusal),
                }
            }

            _ => {}
        }

        true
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
