use std::fs;

use vibeterm_config::{Change, Config, Said, Settings};
use vibeterm_core::KeyEvent;
use vibeterm_ui::{Around, Asked, Panel, Told, Wear};

use super::{App, bound, chosen, interface_of, typeface_of};
use crate::loaded::{Loaded, in_a_line};

impl App {
    pub(super) fn told(&self) -> Told<'_> {
        Told {
            config: &self.dress.config,
            themes: &self.dress.themes,
            theme: &self.dress.theme,
            families: &self.families,
            interface_families: &self.interface_families,
            is_dark: self.dress.is_dark,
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

        if self.has_the_panel_the_keys() {
            self.close_the_settings();
            return;
        }

        if self.panel.is_none() {
            self.leave_the_search();
            self.panel = Some(Box::new(Panel::for_a(self.design())));
            self.lay_out();
        }

        if let Some(panel) = &mut self.panel {
            panel.take_the_keys();
        }

        self.pointer.forget();
        self.is_stale = true;
        self.is_urgent = true;
    }

    pub(super) fn close_the_settings(&mut self) {
        if self.panel.take().is_none() {
            return;
        }

        self.is_stale = true;
        self.is_urgent = true;
        self.try_on(None);
    }

    pub(super) fn has_the_panel_the_keys(&self) -> bool {
        self.panel
            .as_ref()
            .is_some_and(|panel| panel.has_the_keys())
    }

    pub(super) fn give_the_terminal_the_keys(&mut self) {
        self.close_the_settings_in_the_way();

        if let Some(panel) = &mut self.panel {
            panel.give_the_keys_back();
            self.is_stale = true;
        }
    }

    pub(super) fn close_the_settings_in_the_way(&mut self) {
        if self.design() != vibeterm_config::Design::Beside {
            self.close_the_settings();
        }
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

    pub(super) fn wear_what_is_tried(&mut self) {
        let tried = self
            .panel
            .as_ref()
            .and_then(|panel| panel.tries(&self.around()))
            .map(str::to_owned);

        self.try_on(tried);
    }

    pub(super) fn try_on(&mut self, tried: Option<String>) {
        if self.dress.tried != tried {
            self.dress.tried = tried;
            self.wear_the_theme();
        }
    }

    pub(super) fn take_settings(&mut self, loaded: Loaded) {
        let mut faults = loaded.faults;

        self.dress.themes = loaded.themes;

        let config = loaded.config.unwrap_or_else(|| self.dress.config.clone());

        self.wear(config, &mut faults);

        if !faults.is_empty() {
            self.say(&faults.join("\n"));
        }
    }

    fn wear(&mut self, config: Config, faults: &mut Vec<String>) {
        let before = std::mem::replace(&mut self.dress.config, config);
        let config = &self.dress.config;

        if before.font.family != config.font.family {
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

        if before.keys != config.keys {
            self.dress.bound = bound(config);
        }

        let has_new_font = before.font != config.font;
        let has_new_cursor = before.cursor != config.cursor;
        let has_new_length = before.terminal.scrollback_lines != config.terminal.scrollback_lines;
        let lines = config.terminal.scrollback_lines;
        let blinks = config.cursor.blink;
        let has_new_design = before.window.design != config.window.design;
        let shape = self.cursor_shape();

        for open in self.open.values() {
            let mut terminal = open.shell.terminal();

            if has_new_cursor {
                terminal.use_cursor(shape, blinks);
            }

            if has_new_length {
                terminal.keep_lines(lines);
            }
        }

        if has_new_font {
            self.write_anew();
        }

        self.dress_in_the_theme(faults);
        self.is_stale = true;

        if has_new_design {
            self.is_urgent = true;
            self.pointer.is_at_the_chrome = false;
            self.tell_the_tabs();
            self.lay_out();
            self.with_the_panel(Panel::wear_another_design);
            self.wear_what_is_tried();
            self.point();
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

        dress.wear = Wear::of(&theme);
        dress.theme = theme;

        let colours = self.dress.colours();

        for open in self.open.values() {
            open.shell.wear(colours.clone());
        }

        self.is_stale = true;
    }

    pub(super) fn do_what_is_asked(&mut self, asked: Vec<Asked>) {
        self.is_stale = true;

        for asked in asked {
            match asked {
                Asked::Change(change) => self.make(&change),
                Asked::CopyTheme(name) => self.copy_theme(&name),

                Asked::Leave => self.close_the_settings(),
            }
        }

        self.wear_what_is_tried();
    }

    pub(super) fn make(&mut self, change: &Change) {
        let read = change
            .written_to(&self.house.places.config)
            .and_then(|()| Settings::read(&self.house.places.config));

        match read {
            Ok(Settings { config, .. }) => {
                let mut faults = Vec::new();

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
        let is_taken = |name: &str| self.dress.themes.iter().any(|(taken, _)| taken == name);
        let copied = (1..)
            .map(|number| match number {
                1 => format!("{name}-copy"),
                number => format!("{name}-copy-{number}"),
            })
            .find(|name| !is_taken(name))
            .unwrap_or_default();
        let path = self.house.places.themes.join(format!("{copied}.toml"));

        let written = toml::to_string_pretty(&theme)
            .map_err(crate::error::Error::from)
            .and_then(|text| {
                fs::create_dir_all(&self.house.places.themes)
                    .and_then(|()| fs::write(&path, text))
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
