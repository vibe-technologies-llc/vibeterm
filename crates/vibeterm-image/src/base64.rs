use base64::{
    Engine,
    alphabet::STANDARD,
    engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig},
};

use crate::{Error, Result};

const FORGIVING: GeneralPurpose = GeneralPurpose::new(
    &STANDARD,
    GeneralPurposeConfig::new()
        .with_decode_padding_mode(DecodePaddingMode::Indifferent)
        .with_decode_allow_trailing_bits(true),
);

pub fn decoded(text: &[u8]) -> Result<Vec<u8>> {
    FORGIVING
        .decode(text)
        .map_err(|source| Error::NotBase64 { source })
}

pub fn encoded(bytes: &[u8]) -> String {
    FORGIVING.encode(bytes)
}
