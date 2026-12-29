use std::{
    env,
    path::PathBuf,
    process::{Command, Stdio},
    sync::Arc,
    thread,
};

use vibeterm_pty::Program;
use vibeterm_ui::{Closed, Question, TabId};
use vibeterm_vt::{CursorShape, Settings};

use super::{App, Asking, NAME, Open};
use crate::{error::Result, shell::Shell};

impl App {
    pub(super) fn start_the_first(&mut self) -> Result<()> {
        let program = self.program.take().unwrap_or_else(|| self.usual_program());
        let folder = self.first_folder.take();
        let tab = self.tabs.focused().id;

        let shell = self.started(tab, &program, folder)?;

        self.keep(tab, shell);
        Ok(())
    }

    fn usual_program(&self) -> Program {
        self.dress
            .config
            .terminal
            .shell
            .clone()
            .map_or_else(Program::shell_of_this_person, Program::shell)
    }

    fn started(
        &self,
        tab: TabId,
        program: &Program,
        folder: Option<PathBuf>,
    ) -> Result<Arc<Shell>> {
        Shell::start(
            tab,
            program,
            folder.as_deref(),
            self.terminal_settings(),
            self.dress.colours(),
            &self.stage,
            &self.herald,
        )
    }

    pub(super) fn terminal_settings(&self) -> Settings {
        let config = &self.dress.config;

        Settings {
            size: self.layout.grid,
            cell: self.layout.cell,
            scrollback_lines: config.terminal.scrollback_lines,
            cursor: self.cursor_shape(),
            cursor_blinks: config.cursor.blink,
        }
    }

    pub(super) fn cursor_shape(&self) -> CursorShape {
        match self.dress.config.cursor.shape {
            vibeterm_config::CursorShape::Block => CursorShape::Block,
            vibeterm_config::CursorShape::Beam => CursorShape::Beam,
            vibeterm_config::CursorShape::Underline => CursorShape::Underline,
        }
    }

    fn keep(&mut self, tab: TabId, shell: Arc<Shell>) {
        if let Some(tab) = self.tabs.tab_mut(tab) {
            tab.title.clone_from(&shell.program);
        }

        self.open.insert(
            tab,
            Open {
                shell,
                pointer: None,
                watched: super::Watched::default(),
            },
        );
        self.tell_the_tab(tab);
        self.is_stale = true;
    }

    pub(super) fn title_of(&self, tab: TabId) -> String {
        self.tabs
            .open()
            .iter()
            .find(|open| open.id == tab)
            .map_or_else(|| NAME.to_owned(), |open| open.title.clone())
    }

    pub(super) fn title_or_name(&self, tab: TabId, title: String) -> String {
        match self.open.get(&tab) {
            Some(open) if title.trim().is_empty() => open.shell.program.clone(),
            _ => title,
        }
    }

    pub(super) fn open_tab(&mut self) {
        let folder = self.shell().and_then(|shell| shell.folder(&self.host));
        let program = self.usual_program();
        let before = self.tabs.focused().id;
        let tab = self.tabs.open_beside_the_focused(NAME.to_owned());

        self.lay_out();

        match self.started(tab, &program, folder) {
            Ok(shell) => {
                self.keep(tab, shell);
                self.after_a_change_of_tab();
            }

            Err(error) => {
                self.tabs.close(tab);
                self.tabs.focus(before);
                self.say_what_failed(&error);
            }
        }
    }

    pub(super) fn open_window(&mut self) {
        let folder = self.shell().and_then(|shell| shell.folder(&self.host));
        let started = env::current_exe().and_then(|program| {
            let mut command = Command::new(program);

            command
                .arg("--config")
                .arg(&self.places.config)
                .stdin(Stdio::null())
                .env_remove("XDG_ACTIVATION_TOKEN");

            if let Some(folder) = folder {
                command.arg("--working-directory").arg(folder);
            }

            command.spawn()
        });

        match started {
            Ok(mut child) => {
                thread::spawn(move || child.wait());
            }

            Err(error) => self.say_what_failed(&error),
        }
    }

    pub(super) fn focus(&mut self, tab: TabId) {
        if self.tabs.focused().id != tab && self.tabs.focus(tab) {
            self.after_a_change_of_tab();
        }
    }

    pub(super) fn focus_at(&mut self, place: usize) {
        if place != self.tabs.focused_place() && self.tabs.focus_at(place) {
            self.after_a_change_of_tab();
        }
    }

    pub(super) fn focus_beside(&mut self, is_next: bool) {
        if is_next {
            self.tabs.focus_the_next();
        } else {
            self.tabs.focus_the_previous();
        }

        self.after_a_change_of_tab();
    }

    pub(super) fn move_the_tab(&mut self, is_right: bool) {
        let place = self.tabs.focused_place();
        let tab = self.tabs.focused().id;
        let to = if is_right {
            place + 1
        } else {
            place.saturating_sub(1)
        };

        self.tabs.move_to(tab, to);
        self.is_stale = true;
    }

    fn make_way_for_a_question(&mut self) {
        self.close_the_settings_in_the_way();
        self.leave_the_search();
    }

    pub(super) fn leave_the_search(&mut self) {
        if self.search.take().is_none() {
            return;
        }

        for open in self.open.values() {
            open.shell.terminal().stop_searching();
        }
    }

    pub(super) fn focus_the_one_that_waits(&mut self) {
        match self.tabs.the_one_that_waits() {
            Some(tab) => {
                self.close_the_settings_in_the_way();
                self.focus(tab);
            }

            None => self.say_briefly("No other tab waits"),
        }
    }

    fn after_a_change_of_tab(&mut self) {
        self.leave_the_search();
        self.composing.clear();
        self.pointer.forget();
        self.resized_at = None;
        self.is_stale = true;
        self.is_urgent = true;

        if self.is_focused
            && let Some(shell) = self.shell()
        {
            shell.tell_focus(true);
        }
    }

    fn running_in(&self, tab: TabId) -> Option<String> {
        self.open.get(&tab)?.shell.running()
    }

    pub(super) fn ask_to_close(&mut self, tab: TabId) {
        let running = self
            .running_in(tab)
            .filter(|_| self.dress.config.terminal.asks_before_closing);

        match running {
            Some(program) => {
                self.make_way_for_a_question();
                self.question = Some(Question::new(
                    "Close this tab?".to_owned(),
                    format!("{program} is still running."),
                    "Close",
                    Asking::CloseTab(tab),
                ));
                self.is_stale = true;
            }

            None => self.drop_tab(tab),
        }
    }

    pub(super) fn ask_to_close_the_window(&mut self) {
        let running: Vec<String> = self
            .tabs
            .open()
            .iter()
            .filter_map(|tab| self.running_in(tab.id))
            .collect();

        if running.is_empty() || !self.dress.config.terminal.asks_before_closing {
            self.is_over = true;
            return;
        }

        let about = match running.as_slice() {
            [program] => format!("{program} is still running."),
            several => format!("{} programs are still running.", several.len()),
        };

        self.make_way_for_a_question();
        self.question = Some(Question::new(
            "Close the window?".to_owned(),
            about,
            "Close",
            Asking::CloseWindow,
        ));
        self.is_stale = true;
    }

    pub(super) fn drop_tab(&mut self, tab: TabId) {
        let was_focused = self.tabs.focused().id == tab;

        if let Some(open) = self.open.remove(&tab) {
            open.shell.hang_up();
        }

        if self
            .question
            .as_ref()
            .is_some_and(|question| question.means == Asking::CloseTab(tab))
        {
            self.question = None;
        }

        match self.tabs.close(tab) {
            Closed::TheLast => self.is_over = true,
            Closed::NotOpen => {}

            Closed::OneOfSeveral => {
                self.is_stale = true;

                if was_focused {
                    self.after_a_change_of_tab();
                }
            }
        }
    }
}
