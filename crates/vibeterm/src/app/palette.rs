use std::{ffi::OsStr, path::Path, sync::Arc};

use vibeterm_config::{Action, Change};
use vibeterm_core::KeyEvent;
use vibeterm_ui::{Entry, Icon, Knob, Palette, Pane, PaneId, Picked, Tab, knobs, wearing};
use vibeterm_vt::Match;

use super::{App, menu::shortened};
use crate::{
    layouts::{self, fit_to_name_a_file},
    loaded::in_a_line,
    record::{Leaf, SavedTab},
    remote::Connection,
    searching::{Everywhere, Wide},
    seeking::Wanted,
};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Choice {
    Do(Action),
    GoTo(PaneId),
    Wear(String),
    Turn(Change),
    Set(String),
    Connect(String),
    Show(PaneId, Match),
    OpenLayout(String),
    SaveLayout(String),
}

#[derive(Debug, Default)]
pub(super) enum Purpose {
    #[default]
    FindAnything,
    SearchTabs {
        text: String,
        serial: Option<u64>,
    },
    NameALayout {
        text: Option<String>,
        tab: SavedTab,
    },
}

impl App {
    pub(super) fn open_the_palette(&mut self) {
        if self.palette.is_some() {
            self.leave_the_palette();
            return;
        }

        self.show_a_palette(Palette::of(self.choices()), Purpose::FindAnything);
        self.seeker.ask(Wanted::Hosts);
        self.look_for_layouts();
    }

    fn show_a_palette(&mut self, palette: Palette<Choice>, purpose: Purpose) {
        self.leave_the_menu();
        self.leave_the_naming();
        self.leave_the_search();
        self.leave_the_settings();
        self.palette = Some(palette);
        self.palette_is_for = purpose;
        self.answer_the_palette();
        self.pointer.forget();
        self.is_stale = true;
        self.is_urgent = true;
    }

    pub(super) fn search_the_tabs(&mut self) {
        let selected = self
            .shell()
            .and_then(|shell| shell.terminal().selected_text())
            .filter(|text| !text.contains('\n'));
        let mut palette = Palette::answered("Search every tab of this window");

        if let Some(text) = selected {
            palette.insert(&text);
        }

        self.show_a_palette(
            palette,
            Purpose::SearchTabs {
                text: String::new(),
                serial: None,
            },
        );
    }

    pub(super) fn name_a_layout(&mut self) {
        let tab = self.tabs.focused();
        let saved = self.tab_for_record(tab, |pane| Leaf {
            folder: self.folder_for_record(pane),
            command: self.command_for_a_layout(pane),
        });

        let suggested = saved.name.clone().or_else(|| {
            let folder = self.folder_for_record(tab.focused())?;

            Some(Path::new(&folder).file_name()?.to_str()?.to_owned())
        });
        let mut palette = Palette::answered("A name for this layout");

        palette.insert(&suggested.unwrap_or_default());
        self.show_a_palette(
            palette,
            Purpose::NameALayout {
                text: None,
                tab: saved,
            },
        );
    }

    fn command_for_a_layout(&self, pane: PaneId) -> Option<String> {
        let shell = &self.open.get(&pane)?.shell;

        shell.running()?;
        shell.terminal().command_running().map(str::to_owned)
    }

    fn answer_the_palette(&mut self) {
        let Some(palette) = &mut self.palette else {
            return;
        };
        let typed = palette.field.text.clone();

        match &mut self.palette_is_for {
            Purpose::FindAnything => {}

            Purpose::SearchTabs { text, serial } => {
                const NOTHING_TYPED: &str = "On screen, or in what scrolled away";

                if typed.trim().is_empty() {
                    *text = typed;
                    *serial = None;
                    palette.answer(Vec::new(), String::new(), NOTHING_TYPED);

                    if let Some(wide) = &self.wide {
                        wide.stop();
                    }
                } else if typed != *text {
                    let here = self.tabs.focused().id;
                    let mut tabs: Vec<&Tab> = self.tabs.open().iter().collect();

                    tabs.sort_by_key(|tab| tab.id != here);

                    let shells = tabs
                        .iter()
                        .flat_map(|tab| tab.panes())
                        .filter_map(|pane| self.open.get(&pane.id))
                        .map(|open| Arc::clone(&open.shell))
                        .collect();
                    let wide = self
                        .wide
                        .get_or_insert_with(|| Wide::telling(self.herald.clone()));

                    *serial = Some(wide.ask(shells, typed.clone()));
                    *text = typed;
                }
            }

            Purpose::NameALayout { text, tab } => {
                if text.as_ref() == Some(&typed) {
                    return;
                }

                let name = fit_to_name_a_file(&typed);
                let is_there = self
                    .layouts
                    .iter()
                    .any(|layout| Some(&layout.name) == name.as_ref());
                let entries = name.map_or_else(Vec::new, |name| layout_told(&name, is_there, tab));

                palette.answer(entries, String::new(), "A layout needs a name");
                *text = Some(typed);
            }
        }
    }

    pub(super) fn take_what_is_found_everywhere(&mut self, found: Everywhere) {
        let is_awaited = matches!(
            &self.palette_is_for,
            Purpose::SearchTabs { serial, .. } if *serial == Some(found.serial)
        );

        if !is_awaited {
            return;
        }

        let entries = found
            .lines
            .into_iter()
            .map(|(pane, line)| Entry {
                means: Choice::Show(pane, line.at),
                icon: Icon::Terminal,
                about: self.where_it_was_found(pane),
                text: line.text,
                chords: Vec::new(),
                marked: Some(line.marked),
            })
            .collect();
        let told = match (found.count, found.panes) {
            (0, _) => String::new(),
            (count, 1) => count.to_string(),
            (count, panes) => format!("{count} in {panes} panes"),
        };

        if let Some(palette) = &mut self.palette {
            palette.answer(entries, told, "Found in no tab");
            self.is_stale = true;
        }
    }

    fn where_it_was_found(&self, pane: PaneId) -> String {
        if pane == self.focused_pane() {
            return "here".to_owned();
        }

        let name = self
            .tabs
            .tab_of(pane)
            .and_then(|tab| self.tabs.tab(tab))
            .and_then(Tab::given_name)
            .map_or_else(|| self.title_of(pane), str::to_owned);

        shortened(&name)
    }

    pub(super) fn look_for_layouts(&self) {
        self.seeker
            .ask(Wanted::Layouts(self.house.places.layouts.clone()));
    }

    fn save_a_layout(&mut self, name: &str) {
        let Purpose::NameALayout { tab, .. } = std::mem::take(&mut self.palette_is_for) else {
            return;
        };

        match layouts::write(&self.house.places.layouts, name, tab) {
            Ok(path) => {
                self.say_briefly(&format!("Saved as {}", path.display()));
                self.look_for_layouts();
            }

            Err(fault) => self.say_what_failed(&fault),
        }
    }

    pub(super) fn open_a_layout(&mut self, name: &str) {
        let Some(place) = self.layouts.iter().position(|layout| layout.name == name) else {
            return;
        };

        let saved = match &self.layouts[place].tab {
            Ok(tab) => tab.clone(),

            Err(fault) => {
                let told = format!("{name}: {}", in_a_line(fault));

                self.say(&told);
                return;
            }
        };

        self.leave_the_settings();

        let program = self.usual_program();
        let arranged = self.dress.arranged(false);

        let Some(restored) = self.restore_tab(
            saved,
            &program,
            &arranged,
            self.body_with_one_tab_more(&arranged),
        ) else {
            return;
        };

        self.tabs.open_beside_the_focused(restored.tab);

        for (pane, shell) in restored.shells {
            self.keep(pane, shell, None);
        }

        let marks_its_prompts = match program.path.file_name().and_then(OsStr::to_str) {
            Some("fish") => true,
            Some("bash" | "zsh") => self.dress.config.terminal.shell_marks,
            _ => false,
        };

        for (pane, command) in restored.commands {
            let Some(open) = self.open.get(&pane) else {
                continue;
            };

            if marks_its_prompts {
                open.shell.run_once_prompted(command);
            } else {
                open.shell.run(&command);
            }
        }

        self.after_a_change_of_tab();
        self.lay_out();
        self.is_stale = true;
        self.is_urgent = true;
        self.record_dirty = true;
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
            marked: None,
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
                None => Choice::Set(knob.key),
            };

            named(Icon::Settings, &knob.label, &about, means)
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
            .chain(self.layouts.iter().map(|layout| {
                named(
                    Icon::SplitRight,
                    &layout.name,
                    "layout",
                    Choice::OpenLayout(layout.name.clone()),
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
        self.answer_the_palette();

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
            Choice::OpenLayout(name) => self.open_a_layout(&name),
            Choice::SaveLayout(name) => self.save_a_layout(&name),

            Choice::Show(pane, found) => {
                self.focus_pane(pane);

                if let Some(shell) = self.shell() {
                    shell.terminal().show_and_select(found);
                    self.stage.touched(pane);
                }
            }

            Choice::Connect(host) => self.connect_to(Connection::to(&host), None),

            Choice::Wear(name) => {
                if let Some(change) = wearing(&name, &self.told()) {
                    self.make(&change);
                }

                if self.dress.config.theme.named(self.dress.is_dark) != name {
                    self.say(&format!("{name} is worn when the desktop changes"));
                }
            }

            Choice::Set(key) => {
                self.open_settings();
                self.with_the_panel(|panel, around| panel.lead_to(&key, around));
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

fn layout_told(name: &str, is_there: bool, tab: &SavedTab) -> Vec<Entry<Choice>> {
    let row = |icon: Icon, text: String, about: String| Entry {
        means: Choice::SaveLayout(name.to_owned()),
        icon,
        text,
        about,
        chords: Vec::new(),
        marked: None,
    };
    let saves = if is_there { "Save over" } else { "Save as" };
    let panes = tab.leaves().into_iter().map(|leaf| {
        let text = leaf.command.map_or_else(
            || "A shell".to_owned(),
            |command| format!("Runs {}", command.replace('\n', "; ")),
        );
        let about = leaf
            .folder
            .as_deref()
            .and_then(|folder| Path::new(folder).file_name())
            .map(|folder| folder.to_string_lossy().into_owned())
            .unwrap_or_default();

        row(Icon::Terminal, text, about)
    });

    std::iter::once(row(
        Icon::SplitRight,
        format!("{saves} {name}"),
        String::new(),
    ))
    .chain(panes)
    .collect()
}
