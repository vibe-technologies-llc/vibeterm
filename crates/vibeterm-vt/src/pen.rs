use vibeterm_core::Rgb;

use crate::{Attributes, Colour, Pen, Underline, parser::Parameters};

impl Pen {
    pub(crate) fn change(&mut self, said: &Parameters) {
        if said.is_empty() {
            *self = Self {
                link: self.link.take(),
                ..Self::default()
            };

            return;
        }

        let mut groups = said.groups();

        while let Some(group) = groups.next() {
            let code = group[0].unwrap_or(0);

            match code {
                0 => {
                    *self = Self {
                        attributes: if self.attributes.has(Attributes::PROTECTED) {
                            Attributes::PROTECTED
                        } else {
                            Attributes::default()
                        },
                        link: self.link.take(),
                        ..Self::default()
                    };
                }

                1 => self.attributes |= Attributes::BOLD,
                2 => self.attributes |= Attributes::DIM,
                3 => self.attributes |= Attributes::ITALIC,

                4 => {
                    let underline = match group.get(1).copied().flatten().unwrap_or(1) {
                        0 => Underline::None,
                        2 => Underline::Double,
                        3 => Underline::Curly,
                        4 => Underline::Dotted,
                        5 => Underline::Dashed,
                        _ => Underline::Single,
                    };

                    self.attributes = self.attributes.underlined(underline);
                }

                5 | 6 => self.attributes |= Attributes::BLINKING,
                7 => self.attributes |= Attributes::INVERSE,
                8 => self.attributes |= Attributes::HIDDEN,
                9 => self.attributes |= Attributes::STRUCK,
                21 => self.attributes = self.attributes.underlined(Underline::Double),

                22 => {
                    self.attributes = self.attributes.without(Attributes::BOLD | Attributes::DIM);
                }

                23 => self.attributes = self.attributes.without(Attributes::ITALIC),
                24 => self.attributes = self.attributes.underlined(Underline::None),
                25 => self.attributes = self.attributes.without(Attributes::BLINKING),
                27 => self.attributes = self.attributes.without(Attributes::INVERSE),
                28 => self.attributes = self.attributes.without(Attributes::HIDDEN),
                29 => self.attributes = self.attributes.without(Attributes::STRUCK),
                30..=37 => self.foreground = Colour::indexed(code as u8 - 30),
                39 => self.foreground = Colour::DEFAULT,
                40..=47 => self.background = Colour::indexed(code as u8 - 40),
                49 => self.background = Colour::DEFAULT,
                53 => self.attributes |= Attributes::OVERLINED,
                55 => self.attributes = self.attributes.without(Attributes::OVERLINED),
                59 => self.underline = Colour::DEFAULT,
                90..=97 => self.foreground = Colour::indexed(code as u8 - 90 + 8),
                100..=107 => self.background = Colour::indexed(code as u8 - 100 + 8),

                38 | 48 | 58 => {
                    let colour = if group.len() > 1 {
                        colour_within(&group[1..])
                    } else {
                        colour_after(&mut groups)
                    };

                    let Some(colour) = colour else {
                        continue;
                    };

                    match code {
                        38 => self.foreground = colour,
                        48 => self.background = colour,
                        _ => self.underline = colour,
                    }
                }

                _ => {}
            }
        }
    }
}

fn colour_within(said: &[Option<u16>]) -> Option<Colour> {
    let part = |value: &Option<u16>| u8::try_from(value.unwrap_or(0)).ok();

    match said {
        [Some(5), index, ..] => part(index).map(Colour::indexed),

        [Some(2), red, green, blue] | [Some(2), _, red, green, blue, ..] => Some(Colour::direct(
            Rgb::new(part(red)?, part(green)?, part(blue)?),
        )),

        _ => None,
    }
}

fn colour_after<'a>(groups: &mut impl Iterator<Item = &'a [Option<u16>]>) -> Option<Colour> {
    let mut next = || groups.next().map(|group| group[0].unwrap_or(0));

    match next()? {
        5 => u8::try_from(next()?).ok().map(Colour::indexed),

        2 => {
            let (red, green, blue) = (next()?, next()?, next()?);

            Some(Colour::direct(Rgb::new(
                u8::try_from(red).ok()?,
                u8::try_from(green).ok()?,
                u8::try_from(blue).ok()?,
            )))
        }

        _ => None,
    }
}
