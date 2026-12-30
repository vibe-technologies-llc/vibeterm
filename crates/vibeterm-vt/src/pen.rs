use vibeterm_core::Rgb;

use crate::{Attributes, Colour, Pen, Style, Underline, parser::Parameters};

impl Pen {
    pub(crate) fn change(&mut self, said: &Parameters) {
        if said.is_empty() {
            self.style = reset_preserving_protection(self.style);
            self.underline = Colour::DEFAULT;
            return;
        }

        let mut style = self.style;
        let mut next = 0;

        while next < said.len() {
            let place = next;
            let code = said.or_nothing(place);

            next = said.group_after(place);

            match code {
                0 => {
                    style = reset_preserving_protection(style);
                    self.underline = Colour::DEFAULT;
                }

                1 => style.add(Attributes::BOLD),
                2 => style.add(Attributes::DIM),
                3 => style.add(Attributes::ITALIC),

                4 => {
                    let underline = match said_of_the_underline(said, place) {
                        0 => Underline::None,
                        2 => Underline::Double,
                        3 => Underline::Curly,
                        4 => Underline::Dotted,
                        5 => Underline::Dashed,
                        _ => Underline::Single,
                    };

                    style.underline(underline);
                }

                5 | 6 => style.add(Attributes::BLINKING),
                7 => style.add(Attributes::INVERSE),
                8 => style.add(Attributes::HIDDEN),
                9 => style.add(Attributes::STRUCK),
                21 => style.underline(Underline::Double),

                22 => style.remove(Attributes::BOLD | Attributes::DIM),

                23 => style.remove(Attributes::ITALIC),
                24 => style.underline(Underline::None),
                25 => style.remove(Attributes::BLINKING),
                27 => style.remove(Attributes::INVERSE),
                28 => style.remove(Attributes::HIDDEN),
                29 => style.remove(Attributes::STRUCK),
                30..=37 => style.set_foreground(Colour::indexed(code as u8 - 30)),
                39 => style.set_foreground(Colour::DEFAULT),
                40..=47 => style.set_background(Colour::indexed(code as u8 - 40)),
                49 => style.set_background(Colour::DEFAULT),
                53 => style.add(Attributes::OVERLINED),
                55 => style.remove(Attributes::OVERLINED),
                59 => self.underline = Colour::DEFAULT,
                90..=97 => style.set_foreground(Colour::indexed(code as u8 - 90 + 8)),
                100..=107 => style.set_background(Colour::indexed(code as u8 - 100 + 8)),

                38 | 48 | 58 => {
                    let joined = said.joined_to(place);
                    let colour = if joined.is_empty() {
                        colour_after(said, &mut next)
                    } else {
                        colour_within(joined)
                    };

                    let Some(colour) = colour else {
                        continue;
                    };

                    match code {
                        38 => style.set_foreground(colour),
                        48 => style.set_background(colour),
                        _ => self.underline = colour,
                    }
                }

                _ => {}
            }
        }

        self.style = style;
    }
}

fn reset_preserving_protection(style: Style) -> Style {
    if style.attributes().has(Attributes::PROTECTED) {
        Style::of(Colour::DEFAULT, Colour::DEFAULT, Attributes::PROTECTED)
    } else {
        Style::DEFAULT
    }
}

fn said_of_the_underline(said: &Parameters, place: usize) -> u16 {
    const SINGLE: u16 = 1;

    if said.joined_to(place).is_empty() {
        SINGLE
    } else {
        said.or(place + 1, SINGLE)
    }
}

fn colour_within(said: &[u32]) -> Option<Colour> {
    match *said {
        [5, index, ..] => u8::try_from(index).ok().map(Colour::indexed),
        [2, red, green, blue] | [2, _, red, green, blue, ..] => direct(red, green, blue),
        _ => None,
    }
}

fn colour_after(said: &Parameters, next: &mut usize) -> Option<Colour> {
    let mut take = || {
        let place = *next;

        (place < said.len()).then(|| {
            *next = said.group_after(place);
            u32::from(said.or_nothing(place))
        })
    };

    match take()? {
        5 => u8::try_from(take()?).ok().map(Colour::indexed),
        2 => direct(take()?, take()?, take()?),
        _ => None,
    }
}

fn direct(red: u32, green: u32, blue: u32) -> Option<Colour> {
    Some(Colour::direct(Rgb::new(
        u8::try_from(red).ok()?,
        u8::try_from(green).ok()?,
        u8::try_from(blue).ok()?,
    )))
}
