use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::{
    Error, FontSize, Keys, Opacity, Result, Stranger, Themes,
    migration::{MIGRATIONS, brought_up_to_date, newest},
};

const DEFAULT_SCROLLBACK: usize = 10_000;
const DEFAULT_PADDING: u16 = 8;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Config {
    pub version: usize,
    pub theme: Themes,
    pub font: Font,
    pub window: Window,
    pub cursor: Cursor,
    pub terminal: Terminal,
    pub keys: Keys,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Font {
    pub family: Option<String>,
    pub size: FontSize,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Window {
    pub padding: u16,
    pub opacity: Opacity,
    pub gpu: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Cursor {
    pub shape: CursorShape,
    pub blink: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CursorShape {
    #[default]
    Block,
    Beam,
    Underline,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Terminal {
    pub scrollback_lines: usize,
    pub shell: Option<PathBuf>,
    pub copy_on_select: bool,
    pub asks_before_closing: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: newest(MIGRATIONS),
            theme: Themes::default(),
            font: Font::default(),
            window: Window::default(),
            cursor: Cursor::default(),
            terminal: Terminal::default(),
            keys: Keys::default(),
        }
    }
}

impl Default for Window {
    fn default() -> Self {
        Self {
            padding: DEFAULT_PADDING,
            opacity: Opacity::default(),
            gpu: None,
        }
    }
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            scrollback_lines: DEFAULT_SCROLLBACK,
            shell: None,
            copy_on_select: false,
            asks_before_closing: true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub config: Config,
    pub strangers: Vec<Stranger>,
}

impl Settings {
    pub fn read(path: &Path) -> Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => Self::parsed(&text),
            Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(Error::Read {
                path: path.to_path_buf(),
                source,
            }),
        }
    }

    pub fn parsed(text: &str) -> Result<Self> {
        let settings = text.parse::<Table>().map_err(|source| Error::NotToml {
            source: Box::new(source),
        })?;
        let settings = brought_up_to_date(settings, MIGRATIONS)?;

        let mut unread = Vec::new();
        let config: Config = serde_ignored::deserialize(Value::Table(settings), |path| {
            unread.push(path.to_string());
        })
        .map_err(|source| Error::Unreadable {
            source: Box::new(source),
        })?;

        unread.extend(config.keys.unknown().map(|name| format!("keys.{name}")));

        Ok(Self {
            strangers: Stranger::found(text, unread),
            config,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Config, CursorShape, Settings};
    use crate::Error;

    fn parsed(text: &str) -> crate::Result<Config> {
        Settings::parsed(text).map(|settings| settings.config)
    }

    #[test]
    fn what_a_file_leaves_out_is_as_it_is_made() {
        let empty = parsed("").unwrap();
        let sized = parsed("[font]\nsize = 14\n\n[cursor]\nshape = \"beam\"\n").unwrap();

        assert_eq!(empty, Config::default());
        assert_eq!(sized.font.size.points(), 14.0);
        assert_eq!(sized.cursor.shape, CursorShape::Beam);
        assert_eq!(sized.terminal, Config::default().terminal);
    }

    #[test]
    fn a_file_never_written_is_the_defaults() {
        let config = Settings::read(Path::new("/nowhere/vibeterm/config.toml"))
            .unwrap()
            .config;

        assert_eq!(config, Config::default());
    }

    #[test]
    fn settings_written_out_read_back_the_same() {
        let written = toml::to_string(&Config::default()).unwrap();

        assert_eq!(parsed(&written).unwrap(), Config::default());
    }

    #[test]
    fn a_font_size_nobody_could_read_is_refused() {
        for size in ["0.5", "4000", "nan", "\"big\""] {
            let refused = parsed(&format!("[font]\nsize = {size}\n"));

            assert!(matches!(refused, Err(Error::Unreadable { .. })), "{size}");
        }
    }

    #[test]
    fn a_key_nobody_knows_is_told_of_with_its_line_and_changes_nothing() {
        let text = "themes = 1\n\n[font]\nsize = 14\ncolour = \"red\"\n\n[keys]\nfly = \"f1\"\n";
        let settings = Settings::parsed(text).unwrap();
        let told: Vec<(&str, Option<usize>)> = settings
            .strangers
            .iter()
            .map(|stranger| (stranger.key.as_str(), stranger.line))
            .collect();

        assert_eq!(settings.config.font.size.points(), 14.0);
        assert_eq!(
            told,
            [
                ("font.colour", Some(5)),
                ("themes", Some(1)),
                ("keys.fly", Some(8))
            ]
        );
    }

    #[test]
    fn a_theme_is_one_or_a_light_and_a_dark_one() {
        let one = parsed("theme = \"mine\"").unwrap().theme;
        let two = parsed("theme = { light = \"day\", dark = \"night\" }")
            .unwrap()
            .theme;

        assert_eq!((one.named(true), one.named(false)), ("mine", "mine"));
        assert_eq!((two.named(true), two.named(false)), ("night", "day"));
        assert!(two.follows_the_desktop());
    }
}
