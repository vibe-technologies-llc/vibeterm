use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};
use toml::Table;

use crate::{
    Error, FontSize, Result,
    migration::{MIGRATIONS, brought_up_to_date, newest},
};

const DEFAULT_SCROLLBACK: usize = 10_000;
const DEFAULT_PADDING: u16 = 8;

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Config {
    pub version: usize,
    pub theme: Option<String>,
    pub font: Font,
    pub window: Window,
    pub cursor: Cursor,
    pub terminal: Terminal,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Font {
    pub family: Option<String>,
    pub size: FontSize,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Window {
    pub padding: u16,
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
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: newest(MIGRATIONS),
            theme: None,
            font: Font::default(),
            window: Window::default(),
            cursor: Cursor::default(),
            terminal: Terminal::default(),
        }
    }
}

impl Default for Window {
    fn default() -> Self {
        Self {
            padding: DEFAULT_PADDING,
        }
    }
}

impl Default for Terminal {
    fn default() -> Self {
        Self {
            scrollback_lines: DEFAULT_SCROLLBACK,
        }
    }
}

impl Config {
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

        brought_up_to_date(settings, MIGRATIONS)?
            .try_into()
            .map_err(|source| Error::Unreadable {
                source: Box::new(source),
            })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Config, CursorShape};
    use crate::Error;

    #[test]
    fn what_a_file_leaves_out_is_as_it_is_made() {
        let empty = Config::parsed("").unwrap();
        let sized = Config::parsed("[font]\nsize = 14\n\n[cursor]\nshape = \"beam\"\n").unwrap();

        assert_eq!(empty, Config::default());
        assert_eq!(sized.font.size.points(), 14.0);
        assert_eq!(sized.cursor.shape, CursorShape::Beam);
        assert_eq!(sized.terminal, Config::default().terminal);
    }

    #[test]
    fn a_file_never_written_is_the_defaults() {
        let config = Config::read(Path::new("/nowhere/vibeterm/config.toml")).unwrap();

        assert_eq!(config, Config::default());
    }

    #[test]
    fn settings_written_out_read_back_the_same() {
        let written = toml::to_string(&Config::default()).unwrap();

        assert_eq!(Config::parsed(&written).unwrap(), Config::default());
    }

    #[test]
    fn a_font_size_nobody_could_read_is_refused() {
        for size in ["0.5", "4000", "nan", "\"big\""] {
            let refused = Config::parsed(&format!("[font]\nsize = {size}\n"));

            assert!(matches!(refused, Err(Error::Unreadable { .. })), "{size}");
        }
    }
}
