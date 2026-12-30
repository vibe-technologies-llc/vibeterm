use std::{fmt, io, path::PathBuf};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no task named; `cargo xtask help` lists them")]
    NoTask,
    #[error("`{word}` is not a task; `cargo xtask help` lists them")]
    UnknownTask { word: String },
    #[error("`{word}` is one word too many; xtask runs one task at a time")]
    WordTooMany { word: String },
    #[error("{tool} is not installed; {}", .tool.remedy())]
    ToolMissing { tool: Tool },
    #[error("could not start `{program}`")]
    Spawn {
        program: &'static str,
        #[source]
        source: io::Error,
    },
    #[error("the step `{step}` failed (exit code {code:?})")]
    StepFailed {
        step: &'static str,
        code: Option<i32>,
    },
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not write {}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{} is not a manifest cargo would read", path.display())]
    Manifest {
        path: PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },
    #[error("{} is not a lock file cargo would read", path.display())]
    LockFile {
        path: PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },
    #[error("crate `{name}` comes from unsupported source `{origin}`")]
    UnsupportedCrateSource { name: String, origin: String },
    #[error("crate `{name}` {version} has no checksum in Cargo.lock")]
    MissingChecksum { name: String, version: String },
    #[error("a Cargo.lock entry is missing or has a bad `{field}`")]
    MalformedLockEntry { field: &'static str },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Formatter,
    Audit,
    Nextest,
}

impl Tool {
    pub const fn remedy(self) -> &'static str {
        match self {
            Self::Formatter => "put rust-formatter on PATH",
            Self::Audit => "run `cargo install cargo-audit --locked`",
            Self::Nextest => "run `cargo install cargo-nextest --locked`",
        }
    }
}

impl fmt::Display for Tool {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Formatter => "rust-formatter",
            Self::Audit => "cargo-audit",
            Self::Nextest => "cargo-nextest",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
