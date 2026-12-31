use vibeterm_core::Rgb;

use crate::{Colour, ColourKind};

const INDEXED: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colours {
    pub foreground: Rgb,
    pub background: Rgb,
    pub cursor: Rgb,
    pub selection_background: Rgb,
    pub selection_foreground: Option<Rgb>,
    pub indexed: [Rgb; INDEXED],
}

impl Colours {
    pub fn mixed_into(&mut self, other: &Self, mix: impl Fn(Rgb, Rgb) -> Rgb) {
        self.foreground = mix(self.foreground, other.foreground);
        self.background = mix(self.background, other.background);
        self.cursor = mix(self.cursor, other.cursor);
        self.selection_background = mix(self.selection_background, other.selection_background);

        if let (Some(colour), Some(other)) = (self.selection_foreground, other.selection_foreground)
        {
            self.selection_foreground = Some(mix(colour, other));
        }

        for (colour, other) in self.indexed.iter_mut().zip(&other.indexed) {
            *colour = mix(*colour, *other);
        }
    }

    pub fn is_dark(&self) -> bool {
        let Rgb { red, green, blue } = self.background;

        2 * u32::from(red) + 5 * u32::from(green) + u32::from(blue) < 8 * 128
    }

    pub fn resolved(&self, colour: Colour, unless_said: Rgb) -> Rgb {
        match colour.kind() {
            ColourKind::Default => unless_said,
            ColourKind::Indexed(index) => self.indexed[usize::from(index)],
            ColourKind::Direct(colour) => colour,
        }
    }
}

impl Default for Colours {
    fn default() -> Self {
        Self {
            foreground: Rgb::new(255, 255, 255),
            background: Rgb::new(0, 0, 0),
            cursor: Rgb::new(255, 255, 255),
            selection_background: Rgb::new(68, 68, 68),
            selection_foreground: None,
            indexed: [Rgb::new(0, 0, 0); INDEXED],
        }
    }
}

pub fn read(text: &str) -> Option<Rgb> {
    if let Some(digits) = text.strip_prefix('#') {
        let each = digits.len() / 3;

        if digits.len() % 3 != 0 || !(1..=4).contains(&each) || !digits.is_ascii() {
            return None;
        }

        let part = |place: usize| scaled(&digits[place * each..(place + 1) * each], true);

        return Some(Rgb::new(part(0)?, part(1)?, part(2)?));
    }

    let mut parts = text.strip_prefix("rgb:")?.split('/');

    let mut part = || scaled(parts.next()?, false);

    let colour = Rgb::new(part()?, part()?, part()?);

    parts.next().is_none().then_some(colour)
}

pub fn told(colour: Rgb) -> String {
    let Rgb { red, green, blue } = colour;

    format!("rgb:{red:02x}{red:02x}/{green:02x}{green:02x}/{blue:02x}{blue:02x}")
}

fn scaled(digits: &str, by_shifting: bool) -> Option<u8> {
    if !(1..=4).contains(&digits.len()) {
        return None;
    }

    let value = u32::from_str_radix(digits, 16).ok()?;
    let bits = 4 * digits.len() as u32;

    let scaled = if by_shifting {
        (value << 16 >> bits) >> 8
    } else {
        value * 255 / ((1 << bits) - 1)
    };

    Some(scaled as u8)
}

#[cfg(test)]
mod tests {
    use vibeterm_core::Rgb;

    use super::{read, told};

    #[test]
    fn a_colour_is_read_however_a_program_writes_it() {
        let mauve = Rgb::new(0xcb, 0xa6, 0xf7);

        for text in ["rgb:cb/a6/f7", "rgb:cbcb/a6a6/f7f7", "#cba6f7"] {
            assert_eq!(read(text), Some(mauve), "{text}");
        }

        assert_eq!(read("rgb:f/0/f"), Some(Rgb::new(255, 0, 255)));
        assert_eq!(read("#f0f"), Some(Rgb::new(0xf0, 0, 0xf0)));
        assert_eq!(read(&told(mauve)), Some(mauve));
    }

    #[test]
    fn what_is_no_colour_is_not_read() {
        for text in [
            "",
            "#",
            "#12",
            "rgb:",
            "rgb:1/2",
            "rgb:1/2/3/4",
            "rgb:12345/1/1",
            "mauve",
            "#ééé",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
