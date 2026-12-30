use vibeterm_config::{Action, Change};
use vibeterm_core::KeyEvent;
use vibeterm_ui::{Entry, Icon, Knob, Palette, Pane, PaneId, Picked, Tab, knobs, wearing};

use super::App;
use crate::{remote::Connection, seeking::Wanted};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Choice {
    Do(Action),
    GoTo(PaneId),
    Wear(String),
    Turn(Change),
    Set(String),
    Connect(String),
}

impl App {
    pub(super) fn open_the_palette(&mut self) {
        if self.palette.is_some() {
            self.leave_the_palette();
            return;
        }

        self.leave_the_menu();
        self.leave_the_naming();
        self.leave_the_search();
        self.leave_the_settings();
        self.palette = Some(Palette::of(self.choices()));
        self.seeker.ask(Wanted::Hosts);
        self.pointer.forget();
        self.is_stale = true;
        self.is_urgent = true;
    }

    pub(super) fn leave_the_palette(&mut self) {
        if self.palette.take().is_some() {
            self.try_on(None);
            self.is_stale = true;
            self.is_urgent = true;
        }
    }

    fn choices(&self) -> Vec<Entry<Choice>> {
        let named = |icon, text: &str, about: &str, means| Entry {
            means,
            icon,
            text: text.to_owned(),
            about: about.to_owned(),
            chords: Vec::new(),
        };
        let here = self.focused_pane();

        let go_to = |(tab, pane): (&Tab, &Pane)| {
            let text = match (tab.given_name(), tab.is_split()) {
                (Some(given), false) => given.to_owned(),
                (Some(given), true) => format!("{given} · {}", pane.name.whole),
                (None, _) => pane.name.whole.clone(),
            };

            named(Icon::Terminal, &text, "tab", Choice::GoTo(pane.id))
        };
        let act = |action: &Action| Entry {
            chords: self
                .dress
                .config
                .keys
                .of(*action)
                .iter()
                .take(1)
                .map(ToString::to_string)
                .collect(),
            ..named(Icon::Arrow, action.about(), "", Choice::Do(*action))
        };
        let set = |knob: Knob| {
            let about = format!("{} · {}", knob.section, knob.shown);
            let means = match knob.turned {
                Some(change) => Choice::Turn(change),
                None => Choice::Set(knob.label.to_owned()),
            };

            named(Icon::Settings, knob.label, &about, means)
        };
        let wear =
            |(name, _): &(String, _)| named(Icon::Look, name, "theme", Choice::Wear(name.clone()));

        self.tabs
            .open()
            .iter()
            .flat_map(|tab| tab.panes().iter().map(move |pane| (tab, pane)))
            .filter(|(_, pane)| pane.id != here)
            .map(go_to)
            .chain(
                Action::ALL
                    .iter()
                    .filter(|action| **action != Action::OpenPalette)
                    .map(act),
            )
            .chain(self.hosts.iter().map(|host| {
                named(
                    Icon::Terminal,
                    &format!("ssh {host}"),
                    "host",
                    Choice::Connect(host.clone()),
                )
            }))
            .chain(knobs(&self.told()).into_iter().map(set))
            .chain(self.dress.themes.iter().map(wear))
            .collect()
    }

    pub(super) fn type_in_the_palette(&mut self, event: &KeyEvent) {
        if let Some(palette) = &mut self.palette {
            palette.fit(&self.layout.room, &self.measure);

            let picked = palette.typed(event);

            self.take_what_is_picked(picked);
        }
    }

    pub(super) fn take_what_is_picked(&mut self, picked: Picked<Choice>) {
        self.is_stale = true;

        match picked {
            Picked::Nothing => {}
            Picked::Left => self.leave_the_palette(),
            Picked::Moved => self.try_what_is_chosen(),

            Picked::Taken(choice) => {
                self.leave_the_palette();
                self.take_the_choice(choice);
            }
        }
    }

    pub(super) fn try_what_is_chosen(&mut self) {
        let theme = match self.palette.as_ref().and_then(Palette::chosen) {
            Some(Choice::Wear(name)) => Some(name.clone()),
            _ => None,
        };

        self.try_on(theme);
    }

    fn take_the_choice(&mut self, choice: Choice) {
        match choice {
            Choice::Do(action) => self.perform(action, false),
            Choice::GoTo(pane) => self.focus_pane(pane),
            Choice::Turn(change) => self.make(&change),
            Choice::Connect(host) => self.connect_to(Connection::to(&host), None),

            Choice::Wear(name) => {
                if let Some(change) = wearing(&name, &self.told()) {
                    self.make(&change);
                }

                if self.dress.config.theme.named(self.dress.is_dark) != name {
                    self.say(&format!("{name} is worn when the desktop changes"));
                }
            }

            Choice::Set(label) => {
                self.open_settings();

                if let Some(panel) = &mut self.panel {
                    panel.take_text(&label);
                }
            }
        }
    }

    pub(super) fn point_at_the_palette(&mut self) {
        let room = self.room_of_the_palette();
        let (x, y) = (self.pointer.x, self.pointer.y);

        let has_moved = self
            .palette
            .as_mut()
            .is_some_and(|palette| palette.point(x, y, &room, &self.measure));

        if has_moved {
            self.is_stale = true;
        }
    }

    pub(super) fn press_the_palette(&mut self) -> bool {
        let room = self.room_of_the_palette();
        let (x, y) = (self.pointer.x, self.pointer.y);

        let Some(palette) = &mut self.palette else {
            return false;
        };
        let picked = palette.pressed(x, y, &room, &self.measure);

        self.take_what_is_picked(picked);
        true
    }

    pub(super) fn room_of_the_palette(&self) -> vibeterm_ui::Room {
        self.layout.room
    }
}
