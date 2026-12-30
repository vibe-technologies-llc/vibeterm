use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no font of the family `{family}` is installed")]
    FamilyMissing { family: String },
    #[error("no monospace font is installed")]
    NoMonospace,
    #[error("the font {} could not be read", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{} is not a font", path.display())]
    NotAFont { path: PathBuf },
    #[error("the font {} gives a cell no size could use", path.display())]
    MetricsOutOfBounds { path: PathBuf },
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
