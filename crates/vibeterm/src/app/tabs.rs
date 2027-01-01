use std::{env, path::PathBuf, sync::Arc, time::Instant};

use vibeterm_core::GridSize;
use vibeterm_pty::{Program, environment_of_the_host, is_sandboxed};
use vibeterm_ui::{Closed, Host, Name, Pane, PaneId, Question, Rename, Renamed, Tab, TabId};
use vibeterm_vt::{CursorShape, Settings};
use vibeterm_wayland::Event;

use super::{
    App, Asking, AwaitedOpen, Closing, HeldInput, NAME, Open, OpenKind, marking::MarkSearch,
};
use crate::{
    error::{Error, Result},
    folders::{FOLDER_WAIT, KnownFolder},
    house::Opening,
    joining::Waiter,
    remote::Connection,
    scrollback::TempFile,
    shell::Shell,
};

impl App {
    pub(super) fn start_the_first(&mut self) -> Result<()> {
        let is_usual = self.program.is_none();
        let program = self.program.take().unwrap_or_else(|| self.usual_program());
        let folder = self.first_folder.take();
        let waited_for_by = self.waited_for_by.take();
        let pane = self.focused_pane();

        let shell = match self.started(pane, &program, folder.clone()) {
            Err(error) if is_usual => self.start_another_shell(pane, folder, error)?,
            started => started?,
        };

        self.keep(pane, shell, waited_for_by);
        self.record_dirty = true;
        Ok(())
    }

    fn start_another_shell(
        &mut self,
        pane: PaneId,
        folder: Option<PathBuf>,
        error: Error,
    ) -> Result<Arc<Shell>> {
        let others = [
            Program::shell_of_this_person(self.environment.as_deref()),
            Program::shell(PathBuf::from("/bin/sh")),
        ];
        let started = others
            .iter()
            .find_map(|shell| self.started(pane, shell, folder.clone()).ok());

        match started {
            Some(shell) => {
                self.say_what_failed(&error);
                Ok(shell)
            }

            None => Err(error),
        }
    }

    pub(super) fn usual_program(&self) -> Program {
        let environment = environment_of_the_host()
            .map(Vec::as_slice)
            .or(self.environment.as_deref());
        let terminal = &self.dress.config.terminal;

        let shell = terminal.shell.clone().map_or_else(
            || Program::shell_of_this_person(environment),
            Program::shell,
        );

        let Some(scripts) = &self.house.places.shells else {
            return shell;
        };

        if !terminal.shell_marks {
            return shell;
        }

        shell
            .clone()
            .marking_its_prompts(scripts, environment)
            .unwrap_or_else(|error| {
                tracing::warn!(
                    error = &error as &dyn std::error::Error,
                    "the shell will not mark its prompts"
                );
                shell
            })
    }

    pub(super) fn started(
        &self,
        pane: PaneId,
        program: &Program,
        folder: Option<PathBuf>,
    ) -> Result<Arc<Shell>> {
        let shell = Shell::start(
            pane,
            program,
            folder.as_deref(),
            self.environment.as_ref(),
            self.terminal_settings(pane),
            self.dress.colours(),
            self.address(),
        )?;

        shell
            .terminal()
            .break_words_at(&self.dress.config.terminal.word_breaks);

        Ok(shell)
    }

    fn terminal_settings(&self, pane: PaneId) -> Settings {
        let config = &self.dress.config;

        Settings {
            size: self
                .layout
                .place_of(pane)
                .map_or(GridSize::CLASSIC, |place| place.grid),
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

    pub(super) fn keep(&mut self, pane: PaneId, shell: Arc<Shell>, waited_for_by: Option<Waiter>) {
        self.house.has_come_home(pane, self.id, shell.origin());

        self.open.insert(
            pane,
            Open {
                shell,
                pointer: None,
                watched: super::Watched::default(),
                waited_for_by,
                connection: None,
                connected_from: None,
                is_lost: false,
                secret: None,
                temp_file: None,
                transfer: None,
            },
        );
        self.name(pane, String::new());
        self.ask_for_a_folder(pane);
        self.sync_tabs();
        self.is_stale = true;
    }

    pub(super) fn ask_for_a_folder(&self, pane: PaneId) {
        if let Some(open) = self.open.get(&pane) {
            self.folders.ask(Arc::clone(&open.shell), self.host.clone());
        }
    }

    pub(super) fn title_of(&self, pane: PaneId) -> String {
        self.tabs
            .pane(pane)
            .map_or_else(|| NAME.to_owned(), |pane| pane.name.whole.clone())
    }

    pub(super) fn name(&mut self, pane: PaneId, title: String) {
        let Some(open) = self.open.get(&pane) else {
            return;
        };
        let shell = &open.shell;

        let title = if title.trim().is_empty() {
            open.connection.as_ref().map_or_else(
                || shell.program.clone(),
                |connection| format!("ssh {connection}"),
            )
        } else {
            title
        };

        let is_here = open.connection.is_none()
            && self.tabs.pane(pane).is_none_or(|pane| pane.host.is_none());
        let folder = shell.known_folder().filter(|_| is_here);
        let folder = folder.as_deref().and_then(|folder| {
            if env::home_dir().is_some_and(|home| home == folder) {
                Some("~")
            } else {
                folder.to_str()
            }
        });
        let name = Name::of(&title, &shell.program, &self.host).in_folder(folder);

        if let Some(pane) = self.tabs.pane_mut(pane) {
            pane.title = title;
            pane.name = name;
            self.is_stale = true;
        }
    }

    pub(super) fn name_again(&mut self, pane: PaneId) {
        if let Some(title) = self.tabs.pane(pane).map(|pane| pane.title.clone()) {
            self.name(pane, title);
        }
    }

    pub(super) fn take_a_host(&mut self, pane: PaneId, host: Option<Host>) {
        let connected = self
            .open
            .get(&pane)
            .and_then(|open| open.connection.as_ref())
            .and_then(Connection::host);

        let host = host
            .or(connected)
            .map(|host| host.ruled_by(&self.dress.config.hosts));

        if let Some(known) = self.tabs.pane_mut(pane) {
            known.host = host;
        }

        self.name_again(pane);
        self.ask_for_a_folder(pane);
        self.is_stale = true;
    }

    pub(super) fn rule_the_hosts_again(&mut self) {
        let hosts = &self.dress.config.hosts;

        for pane in self.tabs.panes_mut() {
            pane.host = pane.host.take().map(|host| host.ruled_by(hosts));
        }

        self.is_stale = true;
    }

    pub(super) fn is_production(&self, pane: PaneId) -> Option<&Host> {
        self.tabs
            .pane(pane)?
            .host
            .as_ref()
            .filter(|host| host.is_production)
    }

    pub(super) fn open_tab(&mut self) {
        let program = self.usual_program();

        self.open_tab_with(&program, None, None);
    }

    pub(super) fn open_another_like(&mut self, tab: TabId) {
        self.leave_the_settings();
        self.focus(tab);

        match self.connection_of(self.focused_pane()) {
            Ok(connection) => self.connect(connection, None),
            Err(_) => self.open_tab(),
        }
    }

    pub(super) fn open_tab_with(
        &mut self,
        program: &Program,
        connection: Option<Connection>,
        temp_file: Option<TempFile>,
    ) {
        self.request_open(OpenKind::Tab {
            program: program.clone(),
            connection,
            temp_file,
        });
    }

    pub(super) fn open_window(&mut self) {
        self.request_open(OpenKind::Window);
    }

    pub(super) fn request_open(&mut self, kind: OpenKind) {
        let Some(shell) = self.shell() else {
            self.finish_open(kind, None);
            return;
        };

        let serial = self.next_open_serial;

        self.next_open_serial += 1;

        if !self
            .folders
            .ask_for_open(Arc::clone(&shell), self.host.clone(), serial)
        {
            self.finish_open(kind, None);
            return;
        }

        self.awaited_opens.push(AwaitedOpen {
            serial,
            from: shell.pane,
            until: Instant::now() + FOLDER_WAIT,
            kind,
            held: Vec::new(),
        });
    }

    pub(super) fn take_folder_for_open(&mut self, serial: u64, folder: Option<PathBuf>) {
        let Some(place) = self
            .awaited_opens
            .iter()
            .position(|awaited| awaited.serial == serial)
        else {
            return;
        };
        let awaited = self.awaited_opens.remove(place);

        if self.is_over {
            drop_awaited_open(awaited);
            return;
        }

        self.complete_awaited_open(awaited, folder);
    }

    pub(super) fn open_when_due(&mut self, now: Instant) {
        while let Some(place) = self
            .awaited_opens
            .iter()
            .position(|awaited| awaited.until <= now)
        {
            let awaited = self.awaited_opens.remove(place);

            self.folders.timed_out(awaited.from, awaited.serial);

            if let Some(open) = self.open.get(&awaited.from) {
                open.shell.clear_known_folder();
            }

            if self.is_over {
                drop_awaited_open(awaited);
                continue;
            }

            self.complete_awaited_open(awaited, None);
        }
    }

    fn complete_awaited_open(&mut self, awaited: AwaitedOpen, folder: Option<PathBuf>) {
        self.finish_open(awaited.kind, folder);

        for input in awaited.held {
            match input {
                HeldInput::Key(event) => self.take(Event::Key(event)),
                HeldInput::Text(text) => self.take(Event::Committed { text }),
            }
        }
    }

    fn finish_open(&mut self, kind: OpenKind, folder: Option<PathBuf>) {
        match kind {
            OpenKind::Tab {
                program,
                connection,
                temp_file,
            } => {
                if let Some(pane) = self.open_tab_now(&program, connection, folder)
                    && let Some(open) = self.open.get_mut(&pane)
                {
                    open.temp_file = temp_file;
                } else if let Some(temp_file) = temp_file {
                    temp_file.remove();
                }
            }

            OpenKind::Split {
                program,
                connection,
                side,
            } => self.split_now(&program, connection, side, folder),

            OpenKind::Window => {
                self.house.open(Opening {
                    folder,
                    environment: self.environment.clone(),
                    ..Opening::default()
                });
            }
        }
    }

    fn open_tab_now(
        &mut self,
        program: &Program,
        connection: Option<Connection>,
        folder: Option<PathBuf>,
    ) -> Option<PaneId> {
        match self.open_tab_now_result(program, connection, folder) {
            Ok((_, pane)) => Some(pane),

            Err(error) => {
                self.say_what_failed(&error);
                None
            }
        }
    }

    pub(super) fn open_tab_now_result(
        &mut self,
        program: &Program,
        connection: Option<Connection>,
        folder: Option<PathBuf>,
    ) -> Result<(TabId, PaneId)> {
        let before = self.tabs.focused().id;
        let opened = Tab::of(Pane::new(NAME.to_owned()));
        let pane = opened.focused();
        let tab = self.tabs.open_beside_the_focused(opened);

        self.lay_out();

        match self.started(pane, program, folder.clone()) {
            Ok(shell) => {
                if connection.is_none()
                    && let Some(path) = folder.as_ref()
                    && !is_sandboxed()
                {
                    shell.set_known_folder(KnownFolder {
                        folder: Some(path.clone()),
                        here: Some(path.clone()),
                    });
                }

                self.keep_connected(pane, shell, connection, folder);
                self.after_a_change_of_tab();
                Ok((tab, pane))
            }

            Err(error) => {
                self.tabs.close(tab);
                self.tabs.focus(before);
                Err(error)
            }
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
        let at_the_end = if is_next {
            self.tabs.open().len() - 1
        } else {
            0
        };

        if self.panel_aside.is_some() && self.tabs.focused_place() == at_the_end {
            self.open_settings();
            return;
        }

        if is_next {
            self.tabs.focus_the_next();
        } else {
            self.tabs.focus_the_previous();
        }

        self.after_a_change_of_tab();
    }

    pub(super) fn focus_the_former(&mut self) {
        if self.tabs.focus_the_former() {
            self.after_a_change_of_tab();
        }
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
        self.record_dirty = true;
    }

    fn make_way_for_a_question(&mut self) {
        self.leave_the_menu();
        self.leave_the_palette();
        self.leave_the_naming();
        self.leave_the_search();
    }

    pub(super) fn open_naming(&mut self, tab: TabId) {
        let Some(current) = self.tabs.tab(tab).map(|tab| tab.name().whole.clone()) else {
            return;
        };

        self.leave_the_palette();
        self.leave_the_search();
        self.leave_the_settings();
        self.labels = None;
        self.rename = Some(Rename::of(tab, &current));
        self.is_stale = true;
        self.is_urgent = true;
    }

    pub(super) fn leave_the_naming(&mut self) {
        if self.rename.take().is_some() {
            self.is_stale = true;
            self.is_urgent = true;
        }
    }

    pub(super) fn take_renamed(&mut self, renamed: Renamed) {
        match renamed {
            Renamed::Kept(name) => {
                if let Some(rename) = self.rename.take()
                    && let Some(tab) = self.tabs.tab_mut(rename.tab)
                {
                    tab.rename(&name);
                }

                self.is_stale = true;
                self.is_urgent = true;
                self.record_dirty = true;
            }

            Renamed::Left => self.leave_the_naming(),
            Renamed::Nothing => {}
        }
    }

    pub(super) fn leave_the_search(&mut self) {
        self.searcher.stop();
        self.searching = None;
        self.mark_search = MarkSearch::default();

        if self.search.take().is_none() {
            return;
        }

        for open in self.open.values() {
            open.shell.terminal().stop_searching();
            self.stage.touched(open.shell.pane);
        }

        self.look_at_the_chrome();
        self.is_stale = true;
    }

    pub(super) fn focus_the_one_that_waits(&mut self) {
        match self.tabs.the_pane_that_waits() {
            Some(pane) => {
                self.focus_pane(pane);
            }

            None => self.say_briefly("No other tab waits"),
        }
    }

    pub(super) fn after_a_change_of_tab(&mut self) {
        self.let_go_of_what_is_held();
        self.leave_the_settings();
        self.leave_the_menu();
        self.leave_the_palette();
        self.leave_the_naming();
        self.leave_the_search();
        self.composing.clear();
        self.labels = None;
        self.pointer.forget();
        self.resized_at = None;
        self.is_stale = true;
        self.is_urgent = true;
        self.record_dirty = true;
        self.tell_the_focus();
    }

    pub(super) fn tell_the_focus(&mut self) {
        let focused = self.is_focused.then(|| self.focused_pane());

        if focused == self.told_the_focus {
            return;
        }

        for (pane, is_focused) in [(self.told_the_focus, false), (focused, true)] {
            if let Some(open) = pane.and_then(|pane| self.open.get(&pane)) {
                open.shell.tell_focus(is_focused);
            }
        }

        self.told_the_focus = focused;

        if let Some(pane) = focused {
            self.forget_the_notice(pane);
        }
    }

    fn running_in(&self, panes: &[PaneId]) -> Vec<String> {
        panes
            .iter()
            .filter_map(|pane| self.open.get(pane)?.shell.running())
            .collect()
    }

    pub(super) fn ask_to_close(&mut self, tab: TabId) {
        let panes = self
            .tabs
            .tab(tab)
            .map(|tab| tab.split().panes())
            .unwrap_or_default();

        self.ask(&panes, "Close this tab?", Closing::Tab(tab));
    }

    pub(super) fn ask_to_close_several(&mut self, tabs: Vec<TabId>) {
        let panes: Vec<PaneId> = tabs
            .iter()
            .filter_map(|tab| self.tabs.tab(*tab))
            .flat_map(|tab| tab.split().panes())
            .collect();
        let asked = match tabs.len() {
            0 => return,
            1 => "Close the other tab?".to_owned(),
            count => format!("Close {count} tabs?"),
        };

        self.ask(&panes, &asked, Closing::Several(tabs));
    }

    pub(super) fn ask_to_close_the_pane(&mut self, pane: PaneId) {
        match self.tabs.tab_of(pane) {
            Some(tab) if !self.tabs.tab(tab).is_some_and(Tab::is_split) => self.ask_to_close(tab),
            _ => self.ask(&[pane], "Close this pane?", Closing::Pane(pane)),
        }
    }

    pub(super) fn ask_to_close_the_window(&mut self) {
        let panes: Vec<PaneId> = self.open.keys().copied().collect();

        self.ask(&panes, "Close the window?", Closing::Window);
    }

    fn ask(&mut self, about: &[PaneId], asked: &str, means: Closing) {
        let running = self.running_in(about);

        let about = match running.as_slice() {
            [program] => format!("{program} is still running."),
            several => format!("{} programs are still running.", several.len()),
        };

        if running.is_empty() || !self.dress.config.terminal.asks_before_closing {
            self.close_what_was_asked(means);
            return;
        }

        self.make_way_for_a_question();
        self.question = Some(Question::new(
            asked.to_owned(),
            about,
            "Close",
            Asking::Close(means),
        ));
        self.is_stale = true;
    }

    pub(super) fn do_what_was_asked(&mut self, means: Asking) {
        match means {
            Asking::Close(closing) => self.close_what_was_asked(closing),

            Asking::Paste { tab, pane, text } => match pane {
                Some(pane) => self.paste_in_one(pane, &text),
                None => self.paste_in_tab(tab, &text),
            },

            Asking::Connect(connection) => self.connect(connection, None),
            Asking::Send(connection, transfer) => self.transfer(connection, transfer),
        }
    }

    fn close_what_was_asked(&mut self, means: Closing) {
        match means {
            Closing::Tab(tab) => self.shut_tab(tab),
            Closing::Several(tabs) => tabs.into_iter().for_each(|tab| self.shut_tab(tab)),
            Closing::Pane(pane) => self.shut_pane(pane),
            Closing::Window => self.is_over = true,
        }
    }

    pub(super) fn end_the_pane(&mut self, pane: PaneId) {
        let moved = match self.tabs.tab_of(pane) {
            Some(tab) if !self.tabs.tab(tab).is_some_and(Tab::is_split) => self.take_out(tab),
            _ => self.take_pane_out(pane),
        };

        if let Some(moved) = moved {
            for (pane, open) in &moved.open {
                open.hang_up();
                self.folders.forget(*pane);
                self.house.has_gone(*pane);
            }
        }
    }

    pub(super) fn forget_the_question_about(&mut self, pane: PaneId) {
        if self
            .question
            .as_ref()
            .is_some_and(|question| match &question.means {
                Asking::Close(closing) => *closing == Closing::Pane(pane),
                Asking::Paste {
                    pane: Some(into), ..
                } => *into == pane,
                Asking::Paste { pane: None, .. } | Asking::Connect(_) | Asking::Send(..) => false,
            })
        {
            self.question = None;
        }
    }

    pub(super) fn forget_the_tab(&mut self, tab: TabId, was_focused: bool) {
        if self
            .question
            .as_ref()
            .is_some_and(|question| match &question.means {
                Asking::Close(Closing::Tab(closed)) => *closed == tab,
                Asking::Paste { tab: into, .. } => *into == tab,
                _ => false,
            })
        {
            self.question = None;
        }

        if self.rename.as_ref().is_some_and(|rename| rename.tab == tab) {
            self.rename = None;
        }

        self.is_over |= self.open.is_empty();

        match self.tabs.close(tab) {
            Closed::TheLast => self.is_over = true,
            Closed::NotOpen => {}

            Closed::OneOfSeveral => {
                self.sync_tabs();
                self.is_stale = true;
                self.record_dirty = true;

                if was_focused {
                    self.after_a_change_of_tab();
                }
            }
        }
    }
}

fn drop_awaited_open(awaited: AwaitedOpen) {
    if let OpenKind::Tab {
        temp_file: Some(temp),
        ..
    } = awaited.kind
    {
        temp.remove();
    }
}
