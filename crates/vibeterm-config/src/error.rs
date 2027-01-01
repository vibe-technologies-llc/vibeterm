use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("the settings are not TOML")]
    NotToml {
        #[source]
        source: Box<toml::de::Error>,
    },
    #[error("a setting holds what it cannot")]
    Unreadable {
        #[source]
        source: Box<toml::de::Error>,
    },
    #[error("the settings could not be changed")]
    NotEditable {
        #[source]
        source: Box<toml_edit::TomlError>,
    },
    #[error("`{key}` is not a table of settings")]
    NotATable { key: String },
    #[error("could not write {}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("`{text}` is not an option written as SECTION.KEY=VALUE")]
    NotAnOption { text: String },
    #[error("`{key}` belongs to the whole process; say it with --alone")]
    OfTheProcess { key: String },
    #[error("`{key}` is no setting")]
    NoSuchSetting { key: String },
    #[error("the option `{option}` is not taken")]
    OptionNotTaken {
        option: String,
        #[source]
        source: Box<Error>,
    },
    #[error("`version` is not a whole number from 1")]
    NotAVersion,
    #[error("the settings are of version {found}, and this vibeterm reads up to {newest}")]
    FromANewerVibeterm { found: usize, newest: usize },
    #[error("a font size of {points} points is outside {least} to {most}")]
    FontSizeOutOfRange { points: f32, least: f32, most: f32 },
    #[error("an opacity of {opacity} is outside {least} to {most}")]
    OpacityOutOfRange { opacity: f32, least: f32, most: f32 },
    #[error("panes dimmed by {share} are outside 0 to {most}")]
    DimmingOutOfRange { share: f32, most: f32 },
    #[error("a spacing of {pixels} pixels is outside {least} to {most}")]
    SpacingOutOfRange { pixels: i8, least: i8, most: i8 },
    #[error("a window {cells} cells long is outside {least} to {most}")]
    LengthOutOfRange { cells: u16, least: u16, most: u16 },
    #[error("{lines} lines a notch of the wheel is outside 1 to {most}")]
    WheelLinesOutOfRange { lines: u8, most: u8 },
    #[error("a font weight of {weight} is outside {least} to {most}")]
    ThicknessOutOfRange { weight: u16, least: u16, most: u16 },
    #[error("`{text}` is not a font feature written as zero, -calt or ss01=1")]
    NotAFeature { text: String },
    #[error("`{text}` is not a key written as ctrl+shift+c")]
    NotAChord { text: String },
    #[error("`{text}` is more strokes than four")]
    TooManyStrokes { text: String },
    #[error("`{text}` has a `>` with no key after it")]
    StrokeMissing { text: String },
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
