use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::{
    Dimming, Error, Families, Features, FontSize, Hosts, Keys, Length, Menu, Opacity, Overrides,
    Patterns, Result, Sent, Spacing, Stranger, Themes, Thickness, WheelLines,
    migration::{MIGRATIONS, brought_up_to_date, newest},
    stranger::lines_of_entries,
};

const DEFAULT_SCROLLBACK: usize = 10_000;
const DEFAULT_PADDING: u16 = 8;
const DEFAULT_WEB_SEARCH: &str = "https://duckduckgo.com/?q={}";
const DEFAULT_WORD_BREAKS: &str = "\"'`()[]{}<>|,;│";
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
    pub menu: Menu,
    pub hosts: Hosts,
    pub keys: Keys,
    pub send: Sent,
    pub labels: Patterns,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Font {
    pub family: Option<String>,
    pub bold: Option<String>,
    pub italic: Option<String>,
    pub bold_italic: Option<String>,
    pub fallback: Families,
    pub interface: Option<String>,
    pub size: FontSize,
    pub weight: Thickness,
    pub bold_weight: Thickness,
    pub hinting: Hinting,
    pub letter_spacing: Spacing,
    pub line_spacing: Spacing,
    pub ligatures: bool,
    pub features: Features,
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

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Window {
    pub columns: Length,
    pub lines: Length,
    pub padding: u16,
    pub opacity: Opacity,
    pub blur: bool,
    pub restore: bool,
    pub start: Start,
    pub tabs: TabStyle,
    pub tab_strip: TabStripShown,
    pub tabs_at: TabsAt,
    pub host_colours: bool,
    pub dim_panes: Dimming,
    pub gpu: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Cursor {
    pub shape: CursorShape,
    pub blink: bool,
    pub motion: CursorMotion,
    pub speed: CursorSpeed,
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
pub enum CursorSpeed {
    Slow,
    #[default]
    Normal,
    Fast,
    Fastest,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum CursorShape {
    #[default]
    Block,
    Beam,
    Underline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PasteWarning {
    Never,
    #[default]
    Risky,
    Lines,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Start {
    #[default]
    Window,
    Maximized,
    FullScreen,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TabStyle {
    #[default]
    Filled,
    Lines,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TabStripShown {
    #[default]
    Always,
    Several,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TabsAt {
    #[default]
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScrollbarShown {
    #[default]
    AutoHide,
    Always,
    Never,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RightClick {
    #[default]
    Menu,
    Extend,
    Paste,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Bell {
    #[default]
    Flash,
    Sound,
    Both,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Terminal {
    pub scrollback_lines: usize,
    pub scrollbar: ScrollbarShown,
    pub shell: Option<PathBuf>,
    pub editor: Option<String>,
    pub copy_on_select: bool,
    pub word_breaks: String,
    pub focus_follows_mouse: bool,
    pub middle_click_pastes: bool,
    pub right_click: RightClick,
    pub web_search: String,
    pub asks_before_closing: bool,
    pub paste_warning: PasteWarning,
    pub click_moves_cursor: bool,
    pub ctrl_deletes_words: bool,
    pub password_prompt: bool,
    pub smooth_scrolling: bool,
    pub wheel_lines: WheelLines,
    pub ctrl_wheel_zooms: bool,
    pub new_lines: bool,
    pub command_in_sight: bool,
    pub progress_bar: bool,
    pub command_marks: bool,
    pub shell_marks: bool,
    pub notify_after: u32,
    pub bell: Bell,
    pub obeys_programs_inside: bool,
}

impl CursorSpeed {
    pub const fn factor(self) -> f32 {
        match self {
            Self::Slow => 0.45,
            Self::Normal => 1.0,
            Self::Fast => 1.8,
            Self::Fastest => 3.0,
        }
    }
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
            menu: Menu::default(),
            hosts: Hosts::default(),
            keys: Keys::default(),
            send: Sent::default(),
            labels: Patterns::default(),
        }
    }
}

impl Default for Font {
    fn default() -> Self {
        Self {
            family: None,
            bold: None,
            italic: None,
            bold_italic: None,
            fallback: Families::default(),
            interface: None,
            size: FontSize::default(),
            weight: Thickness::REGULAR,
            bold_weight: Thickness::BOLD,
            hinting: Hinting::default(),
            letter_spacing: Spacing::default(),
            line_spacing: Spacing::default(),
            ligatures: false,
            features: Features::default(),
        }
    }
}

impl Default for Window {
    fn default() -> Self {
        Self {
            columns: Length::COLUMNS,
            lines: Length::LINES,
            padding: DEFAULT_PADDING,
            opacity: Opacity::default(),
            blur: false,
            restore: false,
            start: Start::default(),
            tabs: TabStyle::default(),
            tab_strip: TabStripShown::default(),
            tabs_at: TabsAt::default(),
            host_colours: true,
            dim_panes: Dimming::default(),
            gpu: None,
        }
    }
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            scrollback_lines: DEFAULT_SCROLLBACK,
            scrollbar: ScrollbarShown::default(),
            shell: None,
            editor: None,
            copy_on_select: false,
            word_breaks: DEFAULT_WORD_BREAKS.to_owned(),
            focus_follows_mouse: false,
            middle_click_pastes: true,
            right_click: RightClick::default(),
            web_search: DEFAULT_WEB_SEARCH.to_owned(),
            asks_before_closing: true,
            paste_warning: PasteWarning::default(),
            click_moves_cursor: true,
            ctrl_deletes_words: true,
            password_prompt: true,
            smooth_scrolling: true,
            wheel_lines: WheelLines::default(),
            ctrl_wheel_zooms: true,
            new_lines: true,
            command_in_sight: true,
            progress_bar: true,
            command_marks: true,
            shell_marks: true,
            notify_after: DEFAULT_NOTIFY_AFTER,
            bell: Bell::default(),
            obeys_programs_inside: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub config: Config,
    pub strangers: Vec<Stranger>,
    pub lines_of_labels: BTreeMap<String, usize>,
}

impl Settings {
    pub fn read(path: &Path) -> Result<Self> {
        Self::read_under(path, &Overrides::default())
    }

    pub fn read_under(path: &Path, overrides: &Overrides) -> Result<Self> {
        Self::parsed_under(&text_of(path)?, overrides)
    }

    pub fn parsed(text: &str) -> Result<Self> {
        Self::parsed_under(text, &Overrides::default())
    }

    pub fn parsed_under(text: &str, overrides: &Overrides) -> Result<Self> {
        let settings = text.parse::<Table>().map_err(|source| Error::NotToml {
            source: Box::new(source),
        })?;
        let mut settings = brought_up_to_date(settings, MIGRATIONS)?;

        overrides.lay_over(&mut settings)?;

        let mut unread = Vec::new();

        let config: Config = serde_ignored::deserialize(Value::Table(settings), |path| {
            unread.push(path.to_string());
        })
        .map_err(|source| Error::Unreadable {
            source: Box::new(source),
        })?;

        unread.extend(config.keys.unknown().map(|name| format!("keys.{name}")));

        let names = config.labels.iter().map(|(name, _)| name);

        Ok(Self {
            lines_of_labels: lines_of_entries(text, "labels", names),
            strangers: Stranger::found(text, unread),
            config,
        })
    }
}

pub(crate) fn text_of(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(source) => Err(Error::Read {
            path: path.to_path_buf(),
            source,
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use vibeterm_core::{Key, KeyEvent, Modifiers};

    use super::{Bell, Config, CursorShape, Hinting, Settings, Start};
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
    fn features_and_families_are_said_in_a_line_or_a_list() {
        let line =
            parsed("[font]\nfeatures = \"zero, ss01 -calt cv02=3\"\nfallback = \"A B, C\"\n")
                .unwrap()
                .font;
        let list = parsed(
            "[font]\nfeatures = [\"+zero\", \"ss01\", \"-calt\", \"cv02=3\"]\nfallback = [\"A B\", \"C\"]\n",
        )
        .unwrap()
        .font;

        assert_eq!(line, list);
        assert_eq!(
            line.features.as_slice(),
            [(*b"zero", 1), (*b"ss01", 1), (*b"calt", 0), (*b"cv02", 3)]
        );
        assert_eq!(line.fallback.as_slice(), ["A B", "C"]);

        for wrong in ["toolong", "ss1", "ss01=x", "-ss01=2", "ss01=70000"] {
            assert!(
                parsed(&format!("[font]\nfeatures = \"{wrong}\"\n")).is_err(),
                "{wrong}"
            );
        }

        assert!(parsed("[font]\nweight = 50\n").is_err());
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
    fn a_chord_may_send_text_of_ones_own() {
        let config = parsed("[send]\n\"ctrl+backspace\" = \"\\u001b\\u007f\"\n").unwrap();
        let struck = KeyEvent::pressed(Key::Backspace, Modifiers::CONTROL);
        let plain = KeyEvent::pressed(Key::Backspace, Modifiers::NONE);

        assert_eq!(config.send.by(&struck, None), Some("\u{1b}\u{7f}"));
        assert_eq!(config.send.by(&plain, None), None);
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

    #[test]
    fn blur_defaults_to_off_and_is_read_from_window() {
        let default = Config::default();
        let older = parsed("[window]\nopacity = 0.8\n").unwrap();
        let settings = Settings::parsed("[window]\nblur = true\n").unwrap();

        assert!(!default.window.blur);
        assert!(!older.window.blur);
        assert!(settings.strangers.is_empty(), "{:?}", settings.strangers);
        assert!(settings.config.window.blur);
    }

    #[test]
    fn a_new_window_is_an_ordinary_one_unless_the_file_says_how_it_starts() {
        let older = parsed("[window]\ncolumns = 80\n").unwrap();

        assert_eq!(older.window.start, Start::Window);

        for (written, start) in [
            ("window", Start::Window),
            ("maximized", Start::Maximized),
            ("full-screen", Start::FullScreen),
        ] {
            let settings = Settings::parsed(&format!("[window]\nstart = \"{written}\"\n")).unwrap();

            assert!(settings.strangers.is_empty(), "{:?}", settings.strangers);
            assert_eq!(settings.config.window.start, start);
        }

        assert!(Settings::parsed("[window]\nstart = \"minimized\"\n").is_err());
    }

    #[test]
    fn restore_defaults_to_off_and_is_read_from_window() {
        let default = Config::default();
        let older = parsed("[window]\ncolumns = 80\n").unwrap();
        let settings = Settings::parsed("[window]\nrestore = true\n").unwrap();

        assert!(!default.window.restore);
        assert!(!older.window.restore);
        assert!(settings.strangers.is_empty(), "{:?}", settings.strangers);
        assert!(settings.config.window.restore);
    }

    #[test]
    fn mouse_settings_and_word_breaks_have_their_defaults_and_are_read() {
        let default = Config::default();
        let settings = Settings::parsed(
            "[terminal]\nword-breaks = \"-/\"\nfocus-follows-mouse = true\nmiddle-click-pastes = false\n",
        )
        .unwrap();
        let empty = Settings::parsed("[terminal]\nword-breaks = \"\"\n").unwrap();

        assert_eq!(default.terminal.word_breaks, "\"'`()[]{}<>|,;│");
        assert!(!default.terminal.focus_follows_mouse);
        assert!(default.terminal.middle_click_pastes);

        assert!(settings.strangers.is_empty(), "{:?}", settings.strangers);
        assert_eq!(settings.config.terminal.word_breaks, "-/");
        assert!(settings.config.terminal.focus_follows_mouse);
        assert!(!settings.config.terminal.middle_click_pastes);

        assert!(empty.strangers.is_empty(), "{:?}", empty.strangers);
        assert_eq!(empty.config.terminal.word_breaks, "");
    }

    #[test]
    fn the_bell_flashes_unless_the_file_says_how_else_it_rings() {
        let older = parsed("[terminal]\nscrollback-lines = 500\n").unwrap();

        assert_eq!(Config::default().terminal.bell, Bell::Flash);
        assert_eq!(older.terminal.bell, Bell::Flash);

        for (written, bell) in [
            ("flash", Bell::Flash),
            ("sound", Bell::Sound),
            ("both", Bell::Both),
            ("none", Bell::None),
        ] {
            let settings =
                Settings::parsed(&format!("[terminal]\nbell = \"{written}\"\n")).unwrap();

            assert!(settings.strangers.is_empty(), "{:?}", settings.strangers);
            assert_eq!(settings.config.terminal.bell, bell);
        }

        assert!(Settings::parsed("[terminal]\nbell = \"loud\"\n").is_err());
    }

    #[test]
    fn obeys_programs_inside_defaults_to_off_and_is_read() {
        let default = Config::default();
        let older = parsed("[terminal]\nscrollback-lines = 500\n").unwrap();
        let settings = Settings::parsed("[terminal]\nobeys-programs-inside = true\n").unwrap();

        assert!(!default.terminal.obeys_programs_inside);
        assert!(!older.terminal.obeys_programs_inside);
        assert!(settings.strangers.is_empty(), "{:?}", settings.strangers);
        assert!(settings.config.terminal.obeys_programs_inside);
    }
}
