use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::{
    Error, FontSize, Keys, Length, Opacity, Result, Sent, Spacing, Stranger, Themes, WheelLines,
    migration::{MIGRATIONS, brought_up_to_date, newest},
};

const DEFAULT_SCROLLBACK: usize = 10_000;
const DEFAULT_PADDING: u16 = 8;
const DEFAULT_NOTIFY_AFTER: u32 = 10;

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
    pub send: Sent,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Font {
    pub family: Option<String>,
    pub interface: Option<String>,
    pub size: FontSize,
    pub hinting: Hinting,
    pub letter_spacing: Spacing,
    pub line_spacing: Spacing,
    pub ligatures: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Hinting {
    #[default]
    Desktop,
    None,
    Slight,
    Full,
    Strong,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Design {
    Rail,
    Hairline,
    #[default]
    Beside,
    Ledger,
    Island,
}

impl Design {
    pub const ALL: [Self; 5] = [
        Self::Rail,
        Self::Hairline,
        Self::Beside,
        Self::Ledger,
        Self::Island,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Rail => "rail",
            Self::Hairline => "hairline",
            Self::Beside => "beside",
            Self::Ledger => "ledger",
            Self::Island => "island",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Window {
    pub design: Design,
    pub columns: Length,
    pub lines: Length,
    pub padding: u16,
    pub opacity: Opacity,
    pub gpu: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Cursor {
    pub shape: CursorShape,
    pub blink: bool,
    pub motion: CursorMotion,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CursorMotion {
    None,
    #[default]
    Glide,
    Trail,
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
    pub smooth_scrolling: bool,
    pub wheel_lines: WheelLines,
    pub progress_bar: bool,
    pub command_marks: bool,
    pub notify_after: u32,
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
            send: Sent::default(),
        }
    }
}

impl Default for Window {
    fn default() -> Self {
        Self {
            design: Design::default(),
            columns: Length::COLUMNS,
            lines: Length::LINES,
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
            smooth_scrolling: true,
            wheel_lines: WheelLines::default(),
            progress_bar: true,
            command_marks: true,
            notify_after: DEFAULT_NOTIFY_AFTER,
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

    use vibeterm_core::{Key, KeyEvent, Modifiers};

    use super::{Config, CursorShape, Design, Hinting, Settings};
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
    fn a_length_or_a_spacing_nothing_could_use_is_refused() {
        for text in [
            "[window]\ncolumns = 1",
            "[window]\nlines = 2000",
            "[font]\nline-spacing = -9",
            "[font]\nletter-spacing = 1.5",
            "[terminal]\nwheel-lines = 0",
        ] {
            assert!(
                matches!(parsed(text), Err(Error::Unreadable { .. })),
                "{text}"
            );
        }
    }

    #[test]
    fn a_window_and_its_font_are_set_as_other_terminals_set_theirs() {
        let config = parsed(
            "[window]\ncolumns = 100\nlines = 26\n[font]\nsize = 14\nline-spacing = 1\nhinting = \"strong\"\n",
        )
        .unwrap();

        assert_eq!(config.window.columns.cells().get(), 100);
        assert_eq!(config.window.lines.cells().get(), 26);
        assert_eq!(config.font.line_spacing.pixels(), 1);
        assert_eq!(config.font.hinting, Hinting::Strong);
    }

    #[test]
    fn every_design_is_read_by_the_name_it_goes_by() {
        for design in Design::ALL {
            let config = parsed(&format!("[window]\ndesign = \"{}\"\n", design.name())).unwrap();

            assert_eq!(config.window.design, design);
        }
    }

    #[test]
    fn a_chord_may_send_text_of_ones_own() {
        let config = parsed("[send]\n\"ctrl+backspace\" = \"\\u001b\\u007f\"\n").unwrap();
        let struck = KeyEvent::pressed(Key::Backspace, Modifiers::CONTROL);
        let plain = KeyEvent::pressed(Key::Backspace, Modifiers::NONE);

        assert_eq!(config.send.by(&struck), Some("\u{1b}\u{7f}"));
        assert_eq!(config.send.by(&plain), None);
        assert!(Settings::parsed("[send]\nnothing = \"x\"\n").is_err());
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
