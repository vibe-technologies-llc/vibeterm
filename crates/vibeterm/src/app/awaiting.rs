use std::time::Instant;

use vibeterm_config::{Action, Does, Next, Strokes, Waiting};
use vibeterm_core::{Key, KeyEvent, Stroke};
use vibeterm_ui::{Message, TabId};

use super::{App, keyboard::ByTheClipboard, marking::is_for_marking};

pub(super) struct Awaiting {
    waiting: Waiting,
    in_tab: TabId,
}

impl App {
    pub(super) fn is_a_repeat_of_what_was_spent(&mut self, event: &KeyEvent) -> bool {
        if event.stroke == Stroke::Repeat {
            return self.spent.contains(&event.key);
        }

        self.spent.retain(|key| *key != event.key);
        false
    }

    pub(super) fn go_on_waiting(&mut self, event: &KeyEvent) -> bool {
        if event.stroke == Stroke::Release || self.awaiting.is_none() {
            return false;
        }

        self.spend(event);

        if event.stroke == Stroke::Repeat || matches!(event.key, Key::Held(_)) {
            return true;
        }

        let Some(Awaiting { waiting, in_tab }) = self.awaiting.take() else {
            return true;
        };

        self.is_stale = true;
        self.is_urgent = true;

        match waiting.go_on(event) {
            Next::Waits(waiting) => self.awaiting = Some(Awaiting { waiting, in_tab }),
            Next::Done(Does::Act(action)) => self.do_where_one_is(action),
            Next::Done(Does::Send(text)) => self.take_text(&text),
            Next::Dropped => {}
        }

        true
    }

    pub(super) fn begin_waiting(&mut self, event: &KeyEvent) -> bool {
        if event.stroke == Stroke::Release || matches!(event.key, Key::Held(_)) {
            return false;
        }

        let bound = &self.dress.bound;
        let send = &self.dress.config.send;
        let meets = |strokes: Strokes| strokes.first().meets(event).is_some();

        if !bound.longer().any(|(strokes, _)| meets(strokes))
            && !send.longer().any(|(strokes, _)| meets(strokes))
            || !self.is_looking_up_bindings(event)
        {
            return false;
        }

        let sends = self.is_sending_here();
        let longer = send
            .longer()
            .filter(|_| sends)
            .map(|(strokes, text)| (strokes, Does::Send(text)))
            .chain(
                bound
                    .longer()
                    .filter(|(_, action)| self.counts_here(*action))
                    .map(|(strokes, action)| (strokes, Does::Act(action))),
            );
        let met_alone = || {
            let action = bound
                .struck_by(event)
                .filter(|(_, action)| self.counts_here(*action))
                .map(|(meeting, _)| meeting);

            action.max(send.met_by(event).filter(|_| sends))
        };

        let Some(waiting) = Waiting::begun(event, longer, met_alone) else {
            return false;
        };

        self.spend(event);

        if event.stroke == Stroke::Press {
            let in_tab = self.tabs.focused().id;

            self.awaiting = Some(Awaiting { waiting, in_tab });
            self.is_stale = true;
            self.is_urgent = true;
        }

        true
    }

    pub(super) fn stop_waiting(&mut self) {
        if self.awaiting.take().is_some() {
            self.is_stale = true;
            self.is_urgent = true;
        }
    }

    pub(super) fn stop_waiting_where_one_is_no_more(&mut self) {
        let is_left = self.awaiting.as_ref().is_some_and(|awaiting| {
            awaiting.in_tab != self.tabs.focused().id || self.question.is_some()
        });

        if is_left {
            self.stop_waiting();
        }
    }

    pub(super) fn told_the_strokes(&self) -> Option<Message> {
        self.awaiting.as_ref().map(|awaiting| {
            Message::new(&format!("{}…", awaiting.waiting.struck()), Instant::now())
        })
    }

    fn spend(&mut self, event: &KeyEvent) {
        self.swallow(event);

        if event.stroke == Stroke::Press && !self.spent.contains(&event.key) {
            self.spent.push(event.key);
        }
    }

    fn is_looking_up_bindings(&self, event: &KeyEvent) -> bool {
        let is_over_the_terminal =
            self.rename.is_none() && self.palette.is_none() && self.panel.is_none();

        if self.rename.is_none() && self.menu.is_some() {
            return false;
        }

        if is_over_the_terminal
            && (self.labels.is_some()
                || self.search.is_none() && self.is_marking() && is_for_marking(event))
        {
            return false;
        }

        let Some(field) = self.typed_in() else {
            return true;
        };
        let is_for_the_clipboard = match ByTheClipboard::asked_by(event, None) {
            Some(ByTheClipboard::Paste) => true,
            Some(ByTheClipboard::Copy | ByTheClipboard::Cut) => field.selected_text().is_some(),
            None => false,
        };
        let is_for_the_search = is_over_the_terminal && field.is_selected_in_by(event);

        !is_for_the_clipboard && !is_for_the_search
    }

    fn is_sending_here(&self) -> bool {
        self.rename.is_none()
            && self.palette.is_none()
            && self.panel.is_none()
            && self.search.is_none()
            && self.shell().is_some()
    }

    fn counts_here(&self, action: Action) -> bool {
        let edits_a_field = matches!(action, Action::Copy | Action::Paste)
            && self.typed_in().is_some()
            && !self.is_finding_a_chord();

        if edits_a_field {
            true
        } else if self.rename.is_some() {
            false
        } else if self.palette.is_some() {
            action == Action::OpenPalette
        } else if self.panel.is_some() {
            !self.is_the_panel_typing() && self.leads_out_of_the_settings(action)
        } else {
            !self.is_for_the_program(action)
        }
    }

    fn do_where_one_is(&mut self, action: Action) {
        let asked = ByTheClipboard::of(action).filter(|_| !self.is_finding_a_chord());

        if asked.is_some_and(|asked| self.edit_the_field(asked)) || self.rename.is_some() {
            return;
        }

        if self.palette.is_some() {
            if action == Action::OpenPalette {
                self.leave_the_palette();
            }
        } else if self.panel.is_some() {
            self.leave_the_settings_by(action);
        } else {
            self.perform(action, false);
        }
    }
}
