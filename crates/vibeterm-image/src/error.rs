use std::io;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("a picture of {width} by {height} pixels is not between 1 and {most} on each side")]
    SizeOutOfRange { width: u32, height: u32, most: u32 },
    #[error("a picture of {expected} bytes came with {found}")]
    WrongLength { expected: usize, found: usize },
    #[error("a picture is not written in base64")]
    NotBase64 {
        #[source]
        source: base64::DecodeError,
    },
    #[error("a picture does not decompress")]
    NotCompressed {
        #[source]
        source: io::Error,
    },
    #[error("a picture takes more than {most} bytes")]
    TooLarge { most: usize },
    #[error("a picture is not the PNG it is said to be")]
    NotPng {
        #[source]
        source: Box<png::DecodingError>,
    },
    #[error("a picture is not the JPEG it begins as")]
    NotJpeg {
        #[source]
        source: Box<zune_jpeg::errors::DecodeErrors>,
    },
    #[error("a picture is of a format that is not read")]
    OfAnotherFormat,
    #[error("the file of a picture is not named by a path")]
    NotAPath,
    #[error("the file of a picture was named by a program of another machine")]
    NamedFromElsewhere,
    #[error("the file of a picture could not be read")]
    Unreadable {
        #[source]
        source: io::Error,
    },
    #[error("the file of a picture is not a regular one")]
    NotARegularFile,
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
