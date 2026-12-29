pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("no font of the family `{family}` is installed")]
    FamilyMissing { family: String },
    #[error("no monospace font is installed")]
    NoMonospace,
    #[error("the font `{family}` could not be read")]
    Unreadable { family: String },
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
