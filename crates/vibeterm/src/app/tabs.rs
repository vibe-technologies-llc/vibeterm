use std::{
    env,
    path::PathBuf,
    process::{Command, Stdio},
    sync::Arc,
    thread,
};

use vibeterm_pty::Program;
use vibeterm_ui::{Closed, Panel, Question, TabId};
use vibeterm_vt::{CursorShape, Settings};

use super::{App, Asking, Content, NAME};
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

        self.contents.insert(
            tab,
            Content::Shell {
                shell,
                pointer: None,
            },
        );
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
        match self.contents.get(&tab) {
            Some(Content::Shell { shell, .. }) if title.trim().is_empty() => shell.program.clone(),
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

    pub(super) fn open_settings(&mut self) {
        let open = self
            .contents
            .iter()
            .find(|(_, content)| matches!(content, Content::Settings(_)))
            .map(|(tab, _)| *tab);

        if let Some(tab) = open {
            self.focus(tab);
            return;
        }

        let tab = self.tabs.open_beside_the_focused("Settings".to_owned());

        self.contents
            .insert(tab, Content::Settings(Box::<Panel>::default()));
        self.after_a_change_of_tab();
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

    fn after_a_change_of_tab(&mut self) {
        for content in self.contents.values() {
            if let Content::Shell { shell, .. } = content {
                shell.terminal().stop_searching();
            }
        }

        self.search = None;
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
        match self.contents.get(&tab)? {
            Content::Shell { shell, .. } => shell.running(),
            Content::Settings(_) => None,
        }
    }

    pub(super) fn ask_to_close(&mut self, tab: TabId) {
        let running = self
            .running_in(tab)
            .filter(|_| self.dress.config.terminal.asks_before_closing);

        match running {
            Some(program) => {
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

        if let Some(Content::Shell { shell, .. }) = self.contents.remove(&tab) {
            shell.hang_up();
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
