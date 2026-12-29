use std::fs;

use vibeterm_config::{Change, Config, Said, Settings};
use vibeterm_ui::{Asked, Told, Wear};

use super::{App, Content, bound, chosen, typeface_of};
use crate::loaded::{Loaded, in_a_line};

impl App {
    pub(super) fn told(&self) -> Told<'_> {
        Told {
            config: &self.dress.config,
            themes: &self.dress.themes,
            families: &self.families,
            is_dark: self.dress.is_dark,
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
            match typeface_of(config, &self.fonts, faults) {
                Ok(typeface) => self.dress.typeface = typeface,
                Err(error) => faults.push(in_a_line(&error)),
            }
        }

        if before.keys != config.keys {
            self.dress.bound = bound(config);
        }

        let has_new_font = before.font != config.font;
        let has_new_cursor = before.cursor != config.cursor;
        let has_new_length = before.terminal.scrollback_lines != config.terminal.scrollback_lines;
        let lines = config.terminal.scrollback_lines;
        let blinks = config.cursor.blink;
        let shape = self.cursor_shape();

        for content in self.contents.values() {
            let Content::Shell { shell, .. } = content else {
                continue;
            };
            let mut terminal = shell.terminal();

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
    }

    pub(super) fn wear_the_theme(&mut self) {
        self.dress_in_the_theme(&mut Vec::new());
    }

    fn dress_in_the_theme(&mut self, faults: &mut Vec<String>) {
        let dress = &mut self.dress;
        let Ok(theme) = chosen(&dress.config, &dress.themes, dress.is_dark, faults) else {
            return;
        };

        if theme == dress.theme {
            return;
        }

        dress.wear = Wear::of(&theme);
        dress.theme = theme;

        let colours = self.dress.colours();

        for content in self.contents.values() {
            if let Content::Shell { shell, .. } = content {
                shell.wear(colours.clone());
            }
        }

        self.is_stale = true;
    }

    pub(super) fn do_what_is_asked(&mut self, asked: Vec<Asked>) {
        self.is_stale = true;

        for asked in asked {
            match asked {
                Asked::Change(change) => self.make(&change),
                Asked::CopyTheme(name) => self.copy_theme(&name),

                Asked::Leave => {
                    let tab = self.tabs.focused().id;

                    self.drop_tab(tab);
                }
            }
        }
    }

    fn make(&mut self, change: &Change) {
        let read = change
            .written_to(&self.places.config)
            .and_then(|()| Settings::read(&self.places.config));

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
        let path = self.places.themes.join(format!("{copied}.toml"));

        let written = toml::to_string_pretty(&theme)
            .map_err(crate::error::Error::from)
            .and_then(|text| {
                fs::create_dir_all(&self.places.themes)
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
