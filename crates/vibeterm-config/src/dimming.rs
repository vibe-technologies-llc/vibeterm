use serde::{Deserialize, Serialize};

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(try_from = "f32", into = "f32")]
pub struct Dimming(f32);

impl Dimming {
    pub const MOST: f32 = 0.7;

    pub const fn share(self) -> f32 {
        self.0
    }
}

impl Default for Dimming {
    fn default() -> Self {
        Self(0.2)
    }
}

impl TryFrom<f32> for Dimming {
    type Error = Error;

    fn try_from(share: f32) -> Result<Self> {
        if (0.0..=Self::MOST).contains(&share) {
            Ok(Self(share))
        } else {
            Err(Error::DimmingOutOfRange {
                share,
                most: Self::MOST,
            })
        }
    }
}

impl From<Dimming> for f32 {
    fn from(dimming: Dimming) -> Self {
        dimming.0
    }
}
