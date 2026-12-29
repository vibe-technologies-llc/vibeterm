use std::ops::BitOr;

use vibeterm_core::Rgb;

const BLANK: char = ' ';

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Colour {
    #[default]
    Default,
    Indexed(u8),
    Direct(Rgb),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attributes(u8);

impl Attributes {
    pub const BOLD: Self = Self(1);
    pub const DIM: Self = Self(1 << 1);
    pub const ITALIC: Self = Self(1 << 2);
    pub const INVERSE: Self = Self(1 << 3);
    pub const HIDDEN: Self = Self(1 << 4);
    pub const STRUCK: Self = Self(1 << 5);

    pub const fn has(self, asked: Self) -> bool {
        self.0 & asked.0 == asked.0
    }
}

impl BitOr for Attributes {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub letter: char,
    pub foreground: Colour,
    pub background: Colour,
    pub attributes: Attributes,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            letter: BLANK,
            foreground: Colour::Default,
            background: Colour::Default,
            attributes: Attributes::default(),
        }
    }
}
