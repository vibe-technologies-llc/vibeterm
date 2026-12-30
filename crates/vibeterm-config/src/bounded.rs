use std::num::NonZeroU16;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const LEAST_SPACING: i8 = -8;
const MOST_SPACING: i8 = 32;
const LEAST_LENGTH: u16 = 2;
const MOST_LENGTH: u16 = 1000;
const LEAST_WHEEL_LINES: u8 = 1;
const MOST_WHEEL_LINES: u8 = 50;
const LEAST_THICKNESS: u16 = 100;
const MOST_THICKNESS: u16 = 950;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "i8", into = "i8")]
pub struct Spacing(i8);

impl Spacing {
    pub const LEAST: i8 = LEAST_SPACING;
    pub const MOST: i8 = MOST_SPACING;

    pub const fn pixels(self) -> i8 {
        self.0
    }
}

impl TryFrom<i8> for Spacing {
    type Error = Error;

    fn try_from(pixels: i8) -> Result<Self> {
        if (LEAST_SPACING..=MOST_SPACING).contains(&pixels) {
            Ok(Self(pixels))
        } else {
            Err(Error::SpacingOutOfRange {
                pixels,
                least: LEAST_SPACING,
                most: MOST_SPACING,
            })
        }
    }
}

impl From<Spacing> for i8 {
    fn from(spacing: Spacing) -> Self {
        spacing.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct Length(NonZeroU16);

impl Length {
    pub const LEAST: u16 = LEAST_LENGTH;
    pub const MOST: u16 = MOST_LENGTH;

    pub(crate) const COLUMNS: Self = Self(NonZeroU16::new(110).unwrap());
    pub(crate) const LINES: Self = Self(NonZeroU16::new(32).unwrap());

    pub const fn cells(self) -> NonZeroU16 {
        self.0
    }
}

impl TryFrom<u16> for Length {
    type Error = Error;

    fn try_from(cells: u16) -> Result<Self> {
        NonZeroU16::new(cells)
            .filter(|_| (LEAST_LENGTH..=MOST_LENGTH).contains(&cells))
            .map(Self)
            .ok_or(Error::LengthOutOfRange {
                cells,
                least: LEAST_LENGTH,
                most: MOST_LENGTH,
            })
    }
}

impl From<Length> for u16 {
    fn from(length: Length) -> Self {
        length.0.get()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct WheelLines(u8);

impl WheelLines {
    pub const LEAST: u8 = LEAST_WHEEL_LINES;
    pub const MOST: u8 = MOST_WHEEL_LINES;

    pub const fn a_notch(self) -> u8 {
        self.0
    }
}

impl Default for WheelLines {
    fn default() -> Self {
        Self(3)
    }
}

impl TryFrom<u8> for WheelLines {
    type Error = Error;

    fn try_from(lines: u8) -> Result<Self> {
        if (LEAST_WHEEL_LINES..=MOST_WHEEL_LINES).contains(&lines) {
            Ok(Self(lines))
        } else {
            Err(Error::WheelLinesOutOfRange {
                lines,
                most: MOST_WHEEL_LINES,
            })
        }
    }
}

impl From<WheelLines> for u8 {
    fn from(lines: WheelLines) -> Self {
        lines.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "u16", into = "u16")]
pub struct Thickness(u16);

impl Thickness {
    pub const LEAST: u16 = LEAST_THICKNESS;
    pub const MOST: u16 = MOST_THICKNESS;

    pub(crate) const REGULAR: Self = Self(400);
    pub(crate) const BOLD: Self = Self(700);

    pub const fn weight(self) -> u16 {
        self.0
    }
}

impl TryFrom<u16> for Thickness {
    type Error = Error;

    fn try_from(weight: u16) -> Result<Self> {
        if (LEAST_THICKNESS..=MOST_THICKNESS).contains(&weight) {
            Ok(Self(weight))
        } else {
            Err(Error::ThicknessOutOfRange {
                weight,
                least: LEAST_THICKNESS,
                most: MOST_THICKNESS,
            })
        }
    }
}

impl From<Thickness> for u16 {
    fn from(thickness: Thickness) -> Self {
        thickness.0
    }
}
