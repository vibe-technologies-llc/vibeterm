pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("a picture of {width} by {height} pixels is not between 1 and {most} on each side")]
    SizeOutOfRange { width: u32, height: u32, most: u32 },
    #[error("a picture of {expected} bytes came with {found}")]
    WrongLength { expected: usize, found: usize },
}

#[cfg(test)]
mod tests {
    use super::Error;

    #[test]
    fn error_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Error>() <= 128, "{}", size_of::<Error>());
    }
}
