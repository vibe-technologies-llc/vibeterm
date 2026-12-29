use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const DIGITS: usize = 6;

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Rgb {
    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }
}

impl fmt::Display for Rgb {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "#{:02x}{:02x}{:02x}",
            self.red, self.green, self.blue
        )
    }
}

impl FromStr for Rgb {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let refused = || Error::NotAColour {
            text: text.to_owned(),
        };

        let digits = text
            .strip_prefix('#')
            .filter(|digits| digits.len() == DIGITS)
            .filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()))
            .ok_or_else(refused)?;
        let [_, red, green, blue] = u32::from_str_radix(digits, 16)
            .map_err(|_| refused())?
            .to_be_bytes();

        Ok(Self { red, green, blue })
    }
}

impl TryFrom<String> for Rgb {
    type Error = Error;

    fn try_from(text: String) -> Result<Self> {
        text.parse()
    }
}

impl From<Rgb> for String {
    fn from(colour: Rgb) -> Self {
        colour.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::Rgb;
    use crate::Error;

    #[test]
    fn a_colour_reads_back_as_it_was_written() {
        let mauve: Rgb = "#CBa6f7".parse().unwrap();

        assert_eq!(mauve, Rgb::new(0xcb, 0xa6, 0xf7));
        assert_eq!(mauve.to_string(), "#cba6f7");
    }

    #[test]
    fn what_is_not_six_digits_after_a_hash_is_refused() {
        for text in ["", "#", "cba6f7", "#cba6f", "#cba6f70", "#+ba6f7", "#éa6f"] {
            assert_eq!(
                text.parse::<Rgb>(),
                Err(Error::NotAColour {
                    text: text.to_owned()
                })
            );
        }
    }
}
