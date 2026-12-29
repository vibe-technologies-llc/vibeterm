use std::{io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no pseudo-terminal could be opened")]
    Open {
        #[source]
        source: pty_process::Error,
    },
    #[error("the pseudo-terminal could not be resized")]
    Resize {
        #[source]
        source: pty_process::Error,
    },
    #[error("could not start {}", program.display())]
    Start {
        program: PathBuf,
        #[source]
        source: pty_process::Error,
    },
    #[error("the program could not be watched")]
    Watch {
        #[source]
        source: io::Error,
    },
    #[error("could not read what the program wrote")]
    Read {
        #[source]
        source: io::Error,
    },
    #[error("could not write to the program")]
    Write {
        #[source]
        source: io::Error,
    },
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
