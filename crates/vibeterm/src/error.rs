use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("neither XDG_CONFIG_HOME nor HOME says where settings are kept")]
    NoHome,
    #[error("this machine cannot run vibeterm: {missing} of the checks failed")]
    CannotRunHere { missing: usize },
    #[error("the compositor does not say when a frame was presented")]
    CannotTellTheTime,
    #[error("the settings could not be written out")]
    WritingSettings(#[from] toml::ser::Error),
    #[error("could not write {}", path.display())]
    WritingATheme {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not start {}", program.display())]
    NotStartedThere {
        program: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("the vibeterm that is running could not run {}, as its log says", program.display())]
    NotRunThere { program: PathBuf },
    #[error(transparent)]
    Config(#[from] vibeterm_config::Error),
    #[error(transparent)]
    Theme(#[from] vibeterm_theme::Error),
    #[error(transparent)]
    Font(#[from] vibeterm_font::Error),
    #[error(transparent)]
    Session(#[from] vibeterm_pty::Error),
    #[error(transparent)]
    Window(#[from] vibeterm_wayland::Error),
    #[error(transparent)]
    Vulkan(#[from] vibeterm_vk::Error),
    #[error(transparent)]
    Render(#[from] vibeterm_render::Error),
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
