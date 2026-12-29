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
    #[error("`version` is not a whole number from 1")]
    NotAVersion,
    #[error("the settings are of version {found}, and this vibeterm reads up to {newest}")]
    FromANewerVibeterm { found: usize, newest: usize },
    #[error("a font size of {points} points is outside {least} to {most}")]
    FontSizeOutOfRange { points: f32, least: f32, most: f32 },
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
