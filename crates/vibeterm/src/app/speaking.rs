use std::time::Instant;

use super::App;
use crate::aloud::{EVERY, Named, PaneAloud, Told, Voice};

impl App {
    pub(super) fn find_a_voice(&mut self) {
        if self.voice.is_none() {
            let mut voice = Voice::new(&self.herald);

            voice.focus(self.is_focused);
            self.voice = Some(voice);
        }
    }

    pub(super) fn hear_who_listens(&mut self, is_heard: bool) {
        if let Some(voice) = &mut self.voice {
            voice.hear_anew();
        }

        self.speaks_at = is_heard.then(Instant::now);

        if !is_heard {
            self.stage.tell_of_a_change(None);
        }
    }

    pub(super) fn speak_before_long(&mut self) {
        let now = Instant::now();

        self.speaks_at = Some(self.spoke_at.map_or(now, |spoke| now.max(spoke + EVERY)));
    }

    pub(super) fn speak(&mut self, now: Instant) {
        if self.speaks_at.is_none_or(|due| due > now) {
            return;
        }

        self.stage.tell_of_a_change(Some(self.herald.clone()));

        let told = self.what_is_told();

        if let Some(voice) = &mut self.voice {
            voice.tell(told);
        }

        self.speaks_at = None;
        self.spoke_at = Some(now);
    }

    fn what_is_told(&self) -> Told {
        let tab = self.tabs.focused();
        let is_covered = self.panel.is_some();

        let panes = self
            .layout
            .places
            .iter()
            .filter(|_| !is_covered)
            .filter_map(|place| {
                Some(PaneAloud {
                    pane: place.pane,
                    name: self.title_of(place.pane),
                    screen: self.open.get(&place.pane)?.shell.terminal().aloud(),
                })
            })
            .collect();

        let over = if let Some(question) = &self.question {
            Some(question.aloud())
        } else if let Some(rename) = &self.rename {
            Some(rename.aloud())
        } else if let Some(menu) = &self.menu {
            Some(menu.aloud())
        } else if let Some(palette) = &self.palette {
            Some(palette.aloud())
        } else if let Some(search) = &self.search {
            Some(search.aloud())
        } else {
            self.panel.as_ref().map(|panel| panel.aloud(&self.around()))
        };

        Told {
            title: self
                .fixed_title
                .clone()
                .unwrap_or_else(|| tab.title().to_owned()),
            tabs: self
                .tabs
                .open()
                .iter()
                .map(|tab| {
                    let title = tab.title();

                    let told = tab.host().map_or_else(
                        || title.to_owned(),
                        |host| format!("{title}, on {}", host.name),
                    );

                    (tab.id, told)
                })
                .collect(),
            tab: tab.id,
            panes,
            pane: self.focused_pane(),
            over,
            message: self
                .told_the_strokes()
                .or_else(|| self.message.clone())
                .map(|message| message.text),
        }
    }

    pub(super) fn do_what_was_asked_aloud(&mut self, id: u64) {
        let tab = self
            .tabs
            .open()
            .iter()
            .map(|tab| tab.id)
            .find(|tab| Named::Tab(*tab).is(id));
        let pane = self
            .layout
            .places
            .iter()
            .map(|place| place.pane)
            .find(|pane| Named::Pane(*pane).is(id));

        if let Some(tab) = tab {
            self.leave_the_settings();
            self.focus(tab);
        }

        if let Some(pane) = pane {
            self.focus_pane(pane);
        }
    }
}
