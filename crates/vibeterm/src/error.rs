pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the window is not built yet; docs/ROADMAP.md says what comes first")]
    NoWindowYet,
    #[error("neither XDG_CONFIG_HOME nor HOME says where settings are kept")]
    NoHome,
    #[error("this machine cannot run vibeterm: {missing} of the checks failed")]
    CannotRunHere { missing: usize },
    #[error("the settings could not be written out")]
    WritingSettings(#[from] toml::ser::Error),
    #[error(transparent)]
    Config(#[from] vibeterm_config::Error),
    #[error(transparent)]
    Theme(#[from] vibeterm_theme::Error),
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
