use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const LEAST: f32 = 4.0;
const MOST: f32 = 144.0;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(try_from = "f32", into = "f32")]
pub struct FontSize(f32);

impl FontSize {
    pub const LEAST: f32 = LEAST;
    pub const MOST: f32 = MOST;

    pub const fn points(self) -> f32 {
        self.0
    }
}

impl Default for FontSize {
    fn default() -> Self {
        Self(12.0)
    }
}

impl TryFrom<f32> for FontSize {
    type Error = Error;

    fn try_from(points: f32) -> Result<Self> {
        if (LEAST..=MOST).contains(&points) {
            Ok(Self(points))
        } else {
            Err(Error::FontSizeOutOfRange {
                points,
                least: LEAST,
                most: MOST,
            })
        }
    }
}

impl From<FontSize> for f32 {
    fn from(size: FontSize) -> Self {
        size.0
    }
}
