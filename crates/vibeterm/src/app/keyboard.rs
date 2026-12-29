use vibeterm_config::{Action, Design};
use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};
use vibeterm_ui::{Answer, Search, Searched, Side};
use vibeterm_vt::{Scroll, pasted, typed};
use vibeterm_wayland::Clipboard;

use super::App;

const ZOOM_STEP: f32 = 1.1;
const LEAST_ZOOM: f32 = 0.3;
const MOST_ZOOM: f32 = 6.0;
const NO_OUTPUT_KNOWN: &str = "The shell has not said where a command's output is (OSC 133)";

impl App {
    pub(super) fn take_key(&mut self, event: &KeyEvent) {
        if event.stroke == Stroke::Release
            && let Some(place) = self.swallowed.iter().position(|key| *key == event.key)
        {
            self.swallowed.swap_remove(place);
            return;
        }

        if let Some(question) = &mut self.question {
            let answer = question.typed(event);

            self.is_stale = true;
            self.swallow(event);
            self.take_answer(answer);
            return;
        }

        if self.palette.is_some() {
            self.swallow(event);

            if self.action_of(event) == Some(Action::OpenPalette) {
                self.leave_the_palette();
            } else {
                self.type_in_the_palette(event);
            }

            return;
        }

        if self.has_the_panel_the_keys() {
            let is_leaving =
                self.action_of(event) == Some(Action::OpenSettings) && !self.is_the_panel_typing();

            self.swallow(event);

            if is_leaving {
                self.close_the_settings();
            } else {
                self.type_in_the_panel(event);
            }

            return;
        }

        if let Some(text) = self.sent_by(event) {
            self.swallow(event);
            self.take_text(&text);
            return;
        }

        if let Some(action) = self.action_of(event) {
            self.swallow(event);
            self.perform(action, event.stroke == Stroke::Repeat);
            return;
        }

        if let Some(search) = &mut self.search {
            let searched = search.typed(event);

            self.swallow(event);
            self.search_on(searched);
            return;
        }

        self.type_in_the_shell(event);
    }

    fn sent_by(&self, event: &KeyEvent) -> Option<String> {
        if self.search.is_some() || self.shell().is_none() {
            return None;
        }

        self.dress.config.send.by(event).map(str::to_owned)
    }

    fn swallow(&mut self, event: &KeyEvent) {
        if event.stroke == Stroke::Press && !self.swallowed.contains(&event.key) {
            self.swallowed.push(event.key);
        }
    }

    fn is_the_panel_typing(&self) -> bool {
        self.panel.as_ref().is_some_and(|panel| panel.is_typing())
    }

    fn action_of(&self, event: &KeyEvent) -> Option<Action> {
        let action = self
            .dress
            .bound
            .iter()
            .find(|(chord, _)| chord.is_struck_by(event))
            .map(|(_, action)| *action)?;
        let is_for_the_program = scroll_of(action).is_some()
            && self
                .shell()
                .is_some_and(|shell| shell.terminal().is_alternate());

        (!is_for_the_program).then_some(action)
    }

    fn type_in_the_shell(&mut self, event: &KeyEvent) {
        let Some(shell) = self.shell() else {
            return;
        };
        let mut terminal = shell.terminal();

        let Some(bytes) = typed(
            event,
            terminal.modes(),
            terminal.keyboard_flags(),
            terminal.other_keys(),
        ) else {
            return;
        };

        if event.stroke != Stroke::Release && !matches!(event.key, Key::Held(_)) {
            terminal.show_the_end();
            terminal.select_nothing();
            self.pointer.is_hidden = true;
        }

        drop(terminal);
        self.stage.struck();
        shell.write(&bytes);
        self.point();
        self.place_composing();
    }

    pub(super) fn take_held(&mut self, held: Modifiers) {
        let changes_the_tabs = self.design() == Design::Island
            && held.has(Modifiers::ALT) != self.held.has(Modifiers::ALT);

        self.held = held;
        self.is_stale |= changes_the_tabs;
        self.look_for_a_link();
    }

    pub(super) fn take_composing(&mut self, text: String) {
        if text != self.composing {
            self.composing = text;
            self.is_stale = true;
            self.is_urgent = true;
        }

        self.place_composing();
    }

    fn place_composing(&mut self) {
        let Some(shell) = self.shell() else {
            return;
        };
        let at = shell.terminal().cursor();
        let Some(place) = self.layout.place_of(self.focused_pane()) else {
            return;
        };
        let window = self.extent.window();
        let cell = self.layout.cell;
        let scale = self.extent.factor();
        let width = cell.width.get() as f32;
        let height = cell.height.get() as f32;

        let x = window.x + place.cells.x + f32::from(at.column) * width;
        let y = window.y + place.cells.y + f32::from(at.row) * height;

        self.window.compose_at(
            (x / scale) as i32,
            (y / scale) as i32,
            (width / scale) as i32,
            (height / scale) as i32,
        );
    }

    pub(super) fn take_text(&mut self, text: &str) {
        if self.question.is_some() {
            return;
        }

        if self.take_text_in_the_interface(text) {
            return;
        }

        if let Some(shell) = self.shell() {
            shell.terminal().show_the_end();
            self.stage.struck();
            shell.write(text.as_bytes());
        }
    }

    pub(super) fn paste(&mut self, text: &str) {
        if self.question.is_some() || self.take_text_in_the_interface(text) {
            return;
        }

        if let Some(shell) = self.shell() {
            let bytes = {
                let mut terminal = shell.terminal();

                terminal.show_the_end();
                pasted(text, terminal.modes())
            };

            self.stage.struck();
            shell.write(&bytes);
        }
    }

    fn take_text_in_the_interface(&mut self, text: &str) -> bool {
        if let Some(palette) = &mut self.palette {
            palette.insert(text);
            self.is_stale = true;
            self.try_what_is_chosen();
            return true;
        }

        if let Some(panel) = &mut self.panel
            && panel.has_the_keys()
        {
            panel.take_text(text);
            self.is_stale = true;
            return true;
        }

        if let Some(search) = &mut self.search {
            search.field.insert(text);
            self.search_on(Searched::Changed);
            return true;
        }

        false
    }

    pub(super) fn take_answer(&mut self, answer: Option<Answer>) {
        let Some(answer) = answer else {
            return;
        };
        let Some(question) = self.question.take() else {
            return;
        };

        self.is_stale = true;

        if answer == Answer::Yes {
            self.do_what_was_asked(question.means);
        }
    }

    pub(super) fn search_on(&mut self, searched: Searched) {
        let Some(shell) = self.shell() else {
            self.search = None;
            return;
        };
        let Some(search) = &mut self.search else {
            return;
        };
        let mut terminal = shell.terminal();

        self.is_stale = true;

        match searched {
            Searched::Changed => {
                search.found = terminal.search(&search.field.text);
                search.shown = 0;
            }

            Searched::Older => search.shown = terminal.next_match(true),
            Searched::Newer => search.shown = terminal.next_match(false),

            Searched::Left => {
                terminal.stop_searching();
                self.search = None;
            }

            Searched::Nothing => {}
        }
    }

    pub(super) fn perform(&mut self, action: Action, is_repeated: bool) {
        if let Some(scroll) = scroll_of(action) {
            self.scroll(scroll);
            return;
        }

        match action {
            Action::LargerText => return self.zoom(self.dress.zoom * ZOOM_STEP),
            Action::SmallerText => return self.zoom(self.dress.zoom / ZOOM_STEP),
            Action::NextTab => return self.focus_beside(true),
            Action::PreviousTab => return self.focus_beside(false),
            Action::GrowLeft => return self.nudge_the_divider(Side::Left),
            Action::GrowRight => return self.nudge_the_divider(Side::Right),
            Action::GrowUp => return self.nudge_the_divider(Side::Above),
            Action::GrowDown => return self.nudge_the_divider(Side::Below),
            Action::PreviousPrompt => return self.go_to_a_prompt(true),
            Action::NextPrompt => return self.go_to_a_prompt(false),
            _ if is_repeated => return,
            _ => {}
        }

        match action {
            Action::Copy => self.copy(Clipboard::Clipboard),
            Action::Paste => self.paste_from(Clipboard::Clipboard),
            Action::PasteSelection => self.paste_from(Clipboard::Primary),
            Action::SelectAll => self.select_all(),
            Action::CopyOutput => self.copy_the_output(),
            Action::SelectOutput => self.select_the_output(),
            Action::ClearScrollback => self.clear_the_scrollback(),
            Action::Search => self.open_search(),
            Action::OpenTab => self.open_tab(),
            Action::CloseTab => self.ask_to_close_the_pane(self.focused_pane()),
            Action::UndoClose => self.bring_back(),
            Action::SplitRight => self.split(Side::Right),
            Action::SplitDown => self.split(Side::Below),
            Action::PaneLeft => self.focus_the_pane(Side::Left),
            Action::PaneRight => self.focus_the_pane(Side::Right),
            Action::PaneUp => self.focus_the_pane(Side::Above),
            Action::PaneDown => self.focus_the_pane(Side::Below),
            Action::FillTheTab => self.fill_the_tab(),
            Action::EvenOut => self.even_the_panes_out(),

            Action::PaneToTab => {
                self.give_the_pane_a_tab(self.focused_pane(), None);
            }

            Action::MoveTabRight => self.move_the_tab(true),
            Action::MoveTabLeft => self.move_the_tab(false),
            Action::TabOne => self.focus_at(0),
            Action::TabTwo => self.focus_at(1),
            Action::TabThree => self.focus_at(2),
            Action::TabFour => self.focus_at(3),
            Action::TabFive => self.focus_at(4),
            Action::TabSix => self.focus_at(5),
            Action::TabSeven => self.focus_at(6),
            Action::TabEight => self.focus_at(7),
            Action::LastTab => self.focus_at(self.tabs.open().len() - 1),
            Action::WaitingTab => self.focus_the_one_that_waits(),
            Action::OpenWindow => self.open_window(),
            Action::OpenPalette => self.open_the_palette(),
            Action::OpenSettings => self.open_settings(),
            Action::TextAsSet => self.zoom(1.0),
            Action::FullScreen => self
                .window
                .fill_the_screen(!self.extent.states.is_full_screen),
            _ => {}
        }
    }

    pub(super) fn scroll(&mut self, scroll: Scroll) {
        if let Some(shell) = self.shell() {
            shell.terminal().scroll(scroll);
            self.stage.touched(shell.pane);
        }
    }

    fn zoom(&mut self, zoom: f32) {
        self.dress.zoom = zoom.clamp(LEAST_ZOOM, MOST_ZOOM);
        self.write_anew();
    }

    fn open_search(&mut self) {
        if self.shell().is_none() {
            return;
        }

        let selected = self
            .shell()
            .and_then(|shell| shell.terminal().selected_text())
            .filter(|text| !text.contains('\n'));
        let mut search = Search::default();

        self.leave_the_palette();
        self.give_the_terminal_the_keys();

        if let Some(text) = selected {
            search.field.insert(&text);
        }

        self.search = Some(search);
        self.search_on(Searched::Changed);
    }

    fn go_to_a_prompt(&mut self, is_older: bool) {
        if let Some(shell) = self.shell() {
            shell.terminal().go_to_a_prompt(is_older);
            self.stage.touched(shell.pane);
        }
    }

    fn select_the_output(&mut self) {
        if let Some(shell) = self.shell() {
            let is_found = shell.terminal().select_the_last_output();

            if is_found {
                self.stage.touched(shell.pane);
                self.copy(Clipboard::Primary);
            } else {
                self.say(NO_OUTPUT_KNOWN);
            }
        }
    }

    fn copy_the_output(&mut self) {
        let Some(shell) = self.shell() else {
            return;
        };
        let text = shell.terminal().text_of_the_last_output();

        match text {
            Some(text) => {
                self.window.copy(Clipboard::Clipboard, &text);
                self.say_briefly(&format!("Copied {} lines", text.lines().count()));
            }

            None => self.say(NO_OUTPUT_KNOWN),
        }
    }

    fn clear_the_scrollback(&mut self) {
        if let Some(shell) = self.shell() {
            shell.terminal().forget_the_scrollback();
            self.stage.touched(shell.pane);
        }
    }

    fn select_all(&mut self) {
        if let Some(shell) = self.shell() {
            shell.terminal().select_all();
            self.stage.touched(shell.pane);
        }
    }

    pub(super) fn copy(&mut self, to: Clipboard) {
        let text = self
            .shell()
            .and_then(|shell| shell.terminal().selected_text());

        if let Some(text) = text {
            self.window.copy(to, &text);
        }
    }

    pub(super) fn paste_from(&mut self, clipboard: Clipboard) {
        if let Some(text) = self.window.paste(clipboard) {
            self.paste(&text);
        }
    }
}

fn scroll_of(action: Action) -> Option<Scroll> {
    Some(match action {
        Action::ScrollUp => Scroll::Up(1),
        Action::ScrollDown => Scroll::Down(1),
        Action::ScrollPageUp => Scroll::PageUp,
        Action::ScrollPageDown => Scroll::PageDown,
        Action::ScrollToTheTop => Scroll::ToTheTop,
        Action::ScrollToTheBottom => Scroll::ToTheBottom,
        _ => return None,
    })
}
