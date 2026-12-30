use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const LEAST: f32 = 0.1;
const MOST: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(try_from = "f32", into = "f32")]
pub struct Opacity(f32);

impl Opacity {
    pub const LEAST: f32 = LEAST;
    pub const MOST: f32 = MOST;

    pub const fn of_one(self) -> f32 {
        self.0
    }
}

impl Default for Opacity {
    fn default() -> Self {
        Self(MOST)
    }
}

impl TryFrom<f32> for Opacity {
    type Error = Error;

    fn try_from(opacity: f32) -> Result<Self> {
        if (LEAST..=MOST).contains(&opacity) {
            Ok(Self(opacity))
        } else {
            Err(Error::OpacityOutOfRange {
                opacity,
                least: LEAST,
                most: MOST,
            })
        }
    }
}

impl From<Opacity> for f32 {
    fn from(opacity: Opacity) -> Self {
        opacity.0
    }
}
