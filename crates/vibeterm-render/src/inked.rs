use vibeterm_core::Rgb;
use vibeterm_vt::{Attributes, Cell, Colours, View};

const DIMMED_BY: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    pub letter: Rgb,
    pub behind: Rgb,
}

pub fn inked(cell: &Cell, colours: &Colours, is_inverse: bool) -> Ink {
    let foreground = colours.resolved(cell.foreground, colours.foreground);
    let background = colours.resolved(cell.background, colours.background);

    let (letter, behind) = if cell.attributes.has(Attributes::INVERSE) == is_inverse {
        (foreground, background)
    } else {
        (background, foreground)
    };

    Ink {
        letter: if cell.attributes.has(Attributes::HIDDEN) {
            behind
        } else if cell.attributes.has(Attributes::DIM) {
            between(letter, behind)
        } else {
            letter
        },
        behind,
    }
}

pub fn screen_ground(view: &View) -> Rgb {
    if view.is_inverse {
        view.colours.foreground
    } else {
        view.colours.background
    }
}

fn between(one: Rgb, other: Rgb) -> Rgb {
    let part = |one: u8, other: u8| ((u32::from(one) + u32::from(other)) / DIMMED_BY) as u8;

    Rgb::new(
        part(one.red, other.red),
        part(one.green, other.green),
        part(one.blue, other.blue),
    )
}

#[cfg(test)]
mod tests {
    use vibeterm_core::Rgb;
    use vibeterm_vt::{Attributes, Cell, Colour, Colours};

    use super::{Ink, inked};

    const GREEN: Rgb = Rgb::new(0, 200, 0);

    fn colours() -> Colours {
        let mut colours = Colours::default();

        colours.indexed[2] = GREEN;
        colours
    }

    #[test]
    fn a_cell_takes_from_the_theme_what_it_does_not_say_itself() {
        let colours = colours();
        let plain = Cell::default();
        let coloured = Cell {
            foreground: Colour::indexed(2),
            background: Colour::direct(Rgb::new(1, 2, 3)),
            ..plain
        };

        assert_eq!(
            inked(&plain, &colours, false),
            Ink {
                letter: colours.foreground,
                behind: colours.background
            }
        );
        assert_eq!(
            inked(&coloured, &colours, false),
            Ink {
                letter: GREEN,
                behind: Rgb::new(1, 2, 3)
            }
        );
    }

    #[test]
    fn an_inverse_cell_swaps_its_colours_and_a_hidden_one_has_no_letter() {
        let colours = colours();
        let inverse = Cell {
            attributes: Attributes::INVERSE,
            ..Cell::default()
        };
        let hidden = Cell {
            attributes: Attributes::INVERSE | Attributes::HIDDEN,
            ..Cell::default()
        };
        let swapped = Ink {
            letter: colours.background,
            behind: colours.foreground,
        };

        assert_eq!(inked(&inverse, &colours, false), swapped);
        assert_eq!(inked(&Cell::default(), &colours, true), swapped);
        assert_ne!(inked(&inverse, &colours, true), swapped);
        assert_eq!(inked(&hidden, &colours, false).letter, colours.foreground);
    }

    #[test]
    fn a_dim_cell_goes_halfway_to_what_is_behind_it() {
        let dim = Cell {
            attributes: Attributes::DIM,
            ..Cell::default()
        };

        assert_eq!(
            inked(&dim, &Colours::default(), false).letter,
            Rgb::new(127, 127, 127)
        );
    }
}
