use std::io;

use wayland_client::{ConnectError, DispatchError, backend::WaylandError, globals::GlobalError};

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no Wayland compositor answered; vibeterm runs on Wayland alone")]
    NoCompositor {
        #[source]
        source: ConnectError,
    },
    #[error("the compositor did not say what it offers")]
    NoRegistry {
        #[source]
        source: GlobalError,
    },
    #[error("the compositor does not offer {interface}")]
    NotOffered { interface: &'static str },
    #[error("the connection to the compositor broke")]
    ConnectionLost {
        #[source]
        source: WaylandError,
    },
    #[error("the compositor said what could not be understood")]
    NotUnderstood {
        #[source]
        source: Box<DispatchError>,
    },
    #[error("could not wait for what comes next")]
    Waiting {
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
