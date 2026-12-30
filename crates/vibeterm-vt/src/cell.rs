use std::{
    fmt,
    ops::{BitOr, BitOrAssign},
    sync::Arc,
};

use vibeterm_core::Rgb;

pub const BLANK: char = ' ';

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Colour(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColourKind {
    Default,
    Indexed(u8),
    Direct(Rgb),
}

impl Colour {
    pub const DEFAULT: Self = Self(0);

    const BITS: u32 = 26;
    const INDEXED: u8 = 1;
    const DIRECT: u8 = 2;

    pub const fn indexed(index: u8) -> Self {
        Self(u32::from_be_bytes([Self::INDEXED, 0, 0, index]))
    }

    pub const fn direct(Rgb { red, green, blue }: Rgb) -> Self {
        Self(u32::from_be_bytes([Self::DIRECT, red, green, blue]))
    }

    pub const fn kind(self) -> ColourKind {
        match self.0.to_be_bytes() {
            [Self::INDEXED, .., index] => ColourKind::Indexed(index),
            [Self::DIRECT, red, green, blue] => ColourKind::Direct(Rgb { red, green, blue }),
            _ => ColourKind::Default,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Style(u64);

impl Style {
    pub const DEFAULT: Self = Self(0);

    const COLOUR: u64 = (1 << Colour::BITS) - 1;
    const BACKGROUND_SHIFT: u32 = Colour::BITS;
    const ATTRIBUTES_SHIFT: u32 = 2 * Colour::BITS;

    pub const fn of(foreground: Colour, background: Colour, attributes: Attributes) -> Self {
        Self(
            foreground.0 as u64
                | (background.0 as u64) << Self::BACKGROUND_SHIFT
                | Self::bits_of(attributes),
        )
    }

    pub const fn on(background: Colour) -> Self {
        Self::of(Colour::DEFAULT, background, Attributes(0))
    }

    const fn bits_of(attributes: Attributes) -> u64 {
        (attributes.0 as u64) << Self::ATTRIBUTES_SHIFT
    }

    pub const fn foreground(self) -> Colour {
        Colour((self.0 & Self::COLOUR) as u32)
    }

    pub const fn background(self) -> Colour {
        Colour((self.0 >> Self::BACKGROUND_SHIFT & Self::COLOUR) as u32)
    }

    pub const fn attributes(self) -> Attributes {
        Attributes((self.0 >> Self::ATTRIBUTES_SHIFT) as u16)
    }

    pub const fn has_a_background(self) -> bool {
        self.0 & Self::COLOUR << Self::BACKGROUND_SHIFT != 0
    }

    pub const fn set_foreground(&mut self, colour: Colour) {
        self.0 = self.0 & !Self::COLOUR | colour.0 as u64;
    }

    pub const fn set_background(&mut self, colour: Colour) {
        self.0 = self.0 & !(Self::COLOUR << Self::BACKGROUND_SHIFT)
            | (colour.0 as u64) << Self::BACKGROUND_SHIFT;
    }

    pub const fn underline(&mut self, underline: Underline) {
        self.remove(Attributes(Attributes::UNDERLINE_MASK));
        self.add(Attributes(0).underlined(underline));
    }

    pub const fn add(&mut self, attributes: Attributes) {
        self.0 |= Self::bits_of(attributes);
    }

    pub const fn remove(&mut self, attributes: Attributes) {
        self.0 &= !Self::bits_of(attributes);
    }

    pub const fn cell(self, letter: char, span: Span) -> Cell {
        Cell {
            letter,
            foreground: self.foreground(),
            background: self.background(),
            attributes: self.attributes(),
            span,
            has_more: false,
        }
    }
}

impl fmt::Debug for Style {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Style")
            .field("foreground", &self.foreground())
            .field("background", &self.background())
            .field("attributes", &self.attributes())
            .finish()
    }
}

impl fmt::Debug for Colour {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.kind().fmt(formatter)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Underline {
    #[default]
    None,
    Single,
    Double,
    Curly,
    Dotted,
    Dashed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Attributes(u16);

impl Attributes {
    pub const BOLD: Self = Self(1);
    pub const DIM: Self = Self(1 << 1);
    pub const ITALIC: Self = Self(1 << 2);
    pub const INVERSE: Self = Self(1 << 3);
    pub const HIDDEN: Self = Self(1 << 4);
    pub const STRUCK: Self = Self(1 << 5);
    pub const OVERLINED: Self = Self(1 << 6);
    pub const BLINKING: Self = Self(1 << 7);
    pub const PROTECTED: Self = Self(1 << 8);

    const UNDERLINE_SHIFT: u32 = 9;
    const UNDERLINE_MASK: u16 = 0b111 << Self::UNDERLINE_SHIFT;

    pub const fn has(self, asked: Self) -> bool {
        self.0 & asked.0 == asked.0
    }

    pub const fn without(self, dropped: Self) -> Self {
        Self(self.0 & !dropped.0)
    }

    pub const fn underline(self) -> Underline {
        match (self.0 & Self::UNDERLINE_MASK) >> Self::UNDERLINE_SHIFT {
            1 => Underline::Single,
            2 => Underline::Double,
            3 => Underline::Curly,
            4 => Underline::Dotted,
            5 => Underline::Dashed,
            _ => Underline::None,
        }
    }

    pub const fn underlined(self, underline: Underline) -> Self {
        Self(self.0 & !Self::UNDERLINE_MASK | (underline as u16) << Self::UNDERLINE_SHIFT)
    }
}

impl BitOr for Attributes {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for Attributes {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Span {
    #[default]
    One,
    Two,
    SecondHalf,
    LeftForTheNextRow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub letter: char,
    pub foreground: Colour,
    pub background: Colour,
    pub attributes: Attributes,
    pub span: Span,
    pub has_more: bool,
}

impl Cell {
    pub const fn style(&self) -> Style {
        Style::of(self.foreground, self.background, self.attributes)
    }

    pub const BLANK: Self = Self {
        letter: BLANK,
        foreground: Colour::DEFAULT,
        background: Colour::DEFAULT,
        attributes: Attributes(0),
        span: Span::One,
        has_more: false,
    };

    pub fn wears_the_same_as(&self, other: &Self) -> bool {
        self.foreground == other.foreground
            && self.background == other.background
            && self.attributes == other.attributes
    }

    pub fn blank_on(background: Colour) -> Self {
        Self {
            background,
            ..Self::default()
        }
    }

    pub fn is_blank(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for Cell {
    fn default() -> Self {
        Self::BLANK
    }
}

#[derive(Debug, Hash, PartialEq, Eq)]
pub struct Link {
    pub id: Option<String>,
    pub address: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct More {
    pub joined: String,
    pub underline: Colour,
    pub link: Option<Arc<Link>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pen {
    pub style: Style,
    pub underline: Colour,
    pub link: Option<Arc<Link>>,
}

impl Pen {
    pub fn is_plain(&self) -> bool {
        self.style == Style::DEFAULT && !self.writes_more()
    }

    pub fn writes_more(&self) -> bool {
        self.link.is_some() || self.underline != Colour::DEFAULT
    }

    pub fn cell(&self, letter: char, span: Span) -> Cell {
        self.style.cell(letter, span)
    }

    pub fn more(&self) -> More {
        More {
            joined: String::new(),
            underline: self.underline,
            link: self.link.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::Rgb;

    use super::{Attributes, Cell, Colour, ColourKind, Span, Style, Underline};

    #[test]
    fn a_cell_stays_small() {
        assert_eq!(size_of::<Cell>(), 16);
    }

    #[test]
    fn a_style_holds_all_that_a_cell_wears() {
        let brightest = Colour::direct(Rgb::new(255, 255, 255));
        let every = [
            Attributes::BOLD,
            Attributes::DIM,
            Attributes::ITALIC,
            Attributes::INVERSE,
            Attributes::HIDDEN,
            Attributes::STRUCK,
            Attributes::OVERLINED,
            Attributes::BLINKING,
            Attributes::PROTECTED,
        ]
        .into_iter()
        .fold(
            Attributes::default().underlined(Underline::Dashed),
            |all, one| all | one,
        );
        let colours = [
            Colour::DEFAULT,
            Colour::indexed(0),
            Colour::indexed(255),
            Colour::direct(Rgb::new(0, 0, 0)),
            brightest,
        ];

        for foreground in colours {
            for background in colours {
                for attributes in [Attributes::default(), Attributes::BOLD, every] {
                    let mut style = Style::of(foreground, background, attributes);

                    assert_eq!(style.foreground(), foreground);
                    assert_eq!(style.background(), background);
                    assert_eq!(style.attributes(), attributes);
                    assert_eq!(style.cell('v', Span::One).style(), style);
                    assert_eq!(style.has_a_background(), background != Colour::DEFAULT);

                    style.set_foreground(brightest);
                    style.set_background(foreground);
                    style.underline(Underline::Curly);
                    style.remove(Attributes::BOLD);

                    assert_eq!(style.foreground(), brightest);
                    assert_eq!(style.background(), foreground);
                    assert_eq!(
                        style.attributes(),
                        attributes
                            .without(Attributes::BOLD)
                            .underlined(Underline::Curly)
                    );
                }
            }
        }
    }

    #[test]
    fn a_colour_is_what_it_was_made_of() {
        let red = Rgb::new(1, 0, 0);

        assert_eq!(Colour::default().kind(), ColourKind::Default);
        assert_eq!(Colour::indexed(0).kind(), ColourKind::Indexed(0));
        assert_eq!(Colour::indexed(255).kind(), ColourKind::Indexed(255));
        assert_eq!(Colour::direct(red).kind(), ColourKind::Direct(red));
        assert_eq!(
            Colour::direct(Rgb::new(0, 0, 0)).kind(),
            ColourKind::Direct(Rgb::new(0, 0, 0))
        );
    }

    #[test]
    fn an_underline_is_kept_beside_the_other_attributes_and_replaces_the_one_before() {
        let bold = Attributes::BOLD | Attributes::OVERLINED;

        for underline in [
            Underline::Dashed,
            Underline::Dotted,
            Underline::Curly,
            Underline::Double,
            Underline::Single,
            Underline::None,
        ] {
            let underlined = bold.underlined(Underline::Dashed).underlined(underline);

            assert_eq!(underlined.underline(), underline);
            assert!(underlined.has(bold));
        }
    }
}
