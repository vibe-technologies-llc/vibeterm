use std::{
    fs::{self, File},
    io::Write,
    sync::Arc,
    time::Instant,
};

use vibeterm_config::{Change, Config, Font, FontSize, Hinting, Said, Settings, Spacing};
use vibeterm_core::KeyEvent;
use vibeterm_ui::{Around, Asked, Panel, Told, Wear, mixed};
use vibeterm_vt::Colours;

use super::{App, Fading, chosen, interface_of, typeface_of};
use crate::{
    loaded::{Loaded, in_a_line},
    opening::Spot,
    own_labels,
    seeking::Wanted,
    shell::Shell,
};

impl App {
    pub(super) fn told(&self) -> Told<'_> {
        Told {
            config: &self.dress.config,
            themes: &self.dress.themes,
            theme: &self.dress.theme,
            families: &self.families,
            interface_families: &self.interface_families,
            is_dark: self.dress.is_dark,
            held: &self.dress.held,
        }
    }

    pub(super) fn around(&self) -> Around<'_> {
        Around {
            room: self.layout.room,
            told: self.told(),
            measure: &self.measure,
        }
    }

    pub(super) fn open_settings(&mut self) {
        self.leave_the_palette();

        if self.panel.is_some() {
            self.close_the_settings();
            return;
        }

        self.leave_the_naming();
        self.leave_the_search();
        self.let_go_of_what_is_held();
        self.panel = Some(self.panel_aside.take().unwrap_or_default());
        self.lay_out();
        self.pointer.forget();
        self.is_stale = true;
        self.is_urgent = true;
    }

    pub(super) fn leave_the_settings(&mut self) {
        self.let_go_of_what_is_held();

        let asked = self.with_the_panel(Panel::let_go);

        self.do_what_is_asked(asked.unwrap_or_default());

        if let Some(panel) = self.panel.take() {
            self.panel_aside = Some(panel);
            self.lay_out();
            self.is_stale = true;
            self.is_urgent = true;
        }
    }

    pub(super) fn close_the_settings(&mut self) {
        self.let_go_of_what_is_held();

        if self.panel.take().or(self.panel_aside.take()).is_none() {
            return;
        }

        self.lay_out();
        self.is_stale = true;
        self.is_urgent = true;
    }

    pub(super) fn with_the_panel<R>(
        &mut self,
        done: impl FnOnce(&mut Panel, &Around<'_>) -> R,
    ) -> Option<R> {
        let mut panel = self.panel.take()?;

        let result = done(&mut panel, &self.around());

        self.panel = Some(panel);
        Some(result)
    }

    pub(super) fn type_in_the_panel(&mut self, event: &KeyEvent) {
        let asked = self.with_the_panel(|panel, around| panel.typed(event, around));

        self.do_what_is_asked(asked.unwrap_or_default());
        self.point();
    }

    pub(super) fn try_on(&mut self, tried: Option<String>) {
        if self.dress.tried != tried {
            self.dress.tried = tried;
            self.wear_the_theme();
        }
    }

    pub(super) fn take_settings(&mut self, loaded: Loaded) {
        let loaded = loaded.under(&self.house.places.config, &self.dress.options);
        let mut faults = loaded.faults;

        self.dress.themes = loaded.themes;

        let (config, labels) = match loaded.config {
            Some(config) => (config, loaded.labels),
            None => (self.dress.config.clone(), Arc::clone(&self.dress.labels)),
        };

        self.dress.labels = labels;
        self.wear(config, &mut faults);

        if !faults.is_empty() {
            self.say(&faults.join("\n"));
        }
    }

    fn wear(&mut self, config: Config, faults: &mut Vec<String>) {
        let before = std::mem::replace(&mut self.dress.config, config);
        let config = &self.dress.config;

        let of_the_typeface = |font: &Font| Font {
            interface: None,
            size: FontSize::default(),
            hinting: Hinting::default(),
            letter_spacing: Spacing::default(),
            line_spacing: Spacing::default(),
            ligatures: false,
            ..font.clone()
        };

        if of_the_typeface(&before.font) != of_the_typeface(&config.font) {
            match typeface_of(config, &self.house.fonts, faults) {
                Ok(typeface) => self.dress.typeface = typeface,
                Err(error) => faults.push(in_a_line(&error)),
            }
        }

        if (&before.font.family, &before.font.interface)
            != (&config.font.family, &config.font.interface)
        {
            self.dress.interface =
                interface_of(config, &self.house.fonts, &self.dress.typeface, faults);
        }

        let has_new_bindings = before.keys != config.keys || before.send != config.send;

        if before.keys != config.keys {
            self.dress.bound = config.keys.bound();
        }

        let has_new_hosts = before.hosts != config.hosts;
        let has_new_font = before.font != config.font;

        let restore = config.window.restore;
        let obeys = config.terminal.obeys_programs_inside;

        if has_new_bindings {
            self.stop_waiting();
        }

        if has_new_font {
            self.write_anew();
        }

        if has_new_hosts {
            self.rule_the_hosts_again();
        }

        if before.window.restore != restore {
            self.house.set_restore(restore);

            if restore {
                self.record_dirty = true;
            }
        }

        if before.terminal.obeys_programs_inside != obeys {
            self.house.set_obeys_programs_inside(obeys);
        }

        self.set_the_terminals(self.open.values().map(|open| &open.shell), &before);

        self.dress_in_the_theme(faults);
        self.is_stale = true;
    }

    pub(super) fn set_the_terminals<'a>(
        &self,
        shells: impl Iterator<Item = &'a Arc<Shell>>,
        before: &Config,
    ) {
        let config = &self.dress.config;
        let has_new_cursor = before.cursor != config.cursor;
        let has_new_length = before.terminal.scrollback_lines != config.terminal.scrollback_lines;
        let has_new_word_breaks = before.terminal.word_breaks != config.terminal.word_breaks;
        let shape = self.cursor_shape();

        for shell in shells {
            let mut terminal = shell.terminal();

            if has_new_cursor {
                terminal.use_cursor(shape, config.cursor.blink);
            }

            if has_new_length {
                terminal.keep_lines(config.terminal.scrollback_lines);
            }

            if has_new_word_breaks {
                terminal.break_words_at(&config.terminal.word_breaks);
            }
        }
    }

    pub(super) fn wear_the_theme(&mut self) {
        self.dress_in_the_theme(&mut Vec::new());
    }

    fn dress_in_the_theme(&mut self, faults: &mut Vec<String>) {
        let dress = &mut self.dress;
        let tried = dress.tried.as_ref().and_then(|tried| {
            dress
                .themes
                .iter()
                .find(|(name, _)| name == tried)
                .map(|(_, theme)| theme.clone())
        });

        let Some(theme) =
            tried.or_else(|| chosen(&dress.config, &dress.themes, dress.is_dark, faults).ok())
        else {
            return;
        };

        if theme == dress.theme {
            return;
        }

        if !self.dress.is_still && !self.is_hidden {
            let now = Instant::now();

            self.fading = Some(Fading {
                wear: self.worn(now),
                colours: Arc::new(self.colours_shown(now)),
                began: now,
            });
        }

        let dress = &mut self.dress;

        dress.wear = Wear::of(&theme);
        dress.theme = theme;

        let colours = self.dress.colours();

        for open in self.open.values() {
            open.shell.wear(colours.clone());
        }

        self.is_stale = true;
    }

    fn colours_shown(&self, now: Instant) -> Colours {
        let mut colours = self.dress.colours();

        if let Some(fading) = &self.fading {
            let left = 1.0 - fading.share(now);

            colours.mixed_into(&fading.colours, |to, from| mixed(to, from, left));
        }

        colours
    }

    pub(super) fn do_what_is_asked(&mut self, asked: Vec<Asked>) {
        self.is_stale = true;

        for asked in asked {
            match asked {
                Asked::Change(change) => self.make(&change),
                Asked::CopyTheme(name) => self.copy_theme(&name),
                Asked::EditTheFile => self.edit_the_settings_file(),
                Asked::Leave => self.close_the_settings(),
            }
        }
    }

    fn edit_the_settings_file(&mut self) {
        self.leave_the_settings();
        self.seeker.ask(Wanted::Way {
            spot: Spot {
                path: self.house.places.config.clone(),
                line: None,
                column: None,
            },
            editor: self.dress.config.terminal.editor.clone(),
            environment: self.environment.clone(),
        });
    }

    pub(super) fn make(&mut self, change: &Change) {
        let read = change
            .written_to(&self.house.places.config)
            .and_then(|()| Settings::read_under(&self.house.places.config, &self.dress.options));

        match read {
            Ok(Settings {
                config,
                lines_of_labels,
                ..
            }) => {
                let mut faults = Vec::new();

                if config.labels != self.dress.config.labels {
                    self.dress.labels = own_labels::compiled(&config.labels, &lines_of_labels).0;
                }

                self.wear(config, &mut faults);

                if !faults.is_empty() {
                    self.say(&faults.join("\n"));
                }
            }

            Err(error) => self.say_what_failed(&error),
        }
    }

    fn copy_theme(&mut self, name: &str) {
        let Some(theme) = self
            .dress
            .themes
            .iter()
            .find(|(named, _)| named == name)
            .map(|(_, theme)| theme.clone())
        else {
            return;
        };
        let folder = &self.house.places.themes;
        let is_taken = |name: &str| {
            self.dress.themes.iter().any(|(taken, _)| taken == name)
                || folder
                    .join(format!("{name}.toml"))
                    .symlink_metadata()
                    .is_ok()
        };
        let copied = (1..)
            .map(|number| match number {
                1 => format!("{name}-copy"),
                number => format!("{name}-copy-{number}"),
            })
            .find(|name| !is_taken(name))
            .unwrap_or_default();
        let path = folder.join(format!("{copied}.toml"));

        let written = toml::to_string_pretty(&theme)
            .map_err(crate::error::Error::from)
            .and_then(|text| {
                fs::create_dir_all(folder)
                    .and_then(|()| File::create_new(&path)?.write_all(text.as_bytes()))
                    .map_err(|source| crate::error::Error::WritingATheme {
                        path: path.clone(),
                        source,
                    })
            });

        match written {
            Ok(()) => {
                self.dress.themes.push((copied.clone(), theme));
                self.dress
                    .themes
                    .sort_by(|(one, _), (other, _)| one.cmp(other));

                if !self.dress.config.theme.follows_the_desktop() {
                    self.make(&Change::of("theme", Said::Text(copied)));
                }

                self.say(&format!("The copy to edit is {}", path.display()));
            }

            Err(error) => self.say_what_failed(&error),
        }
    }
}
