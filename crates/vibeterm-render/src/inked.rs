use vibeterm_core::Rgb;
use vibeterm_theme::Theme;
use vibeterm_vt::{Attributes, Cell, Colour};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ink {
    pub letter: Rgb,
    pub behind: Rgb,
}

pub fn inked(cell: &Cell, theme: &Theme) -> Ink {
    let foreground = resolved(cell.foreground, theme.foreground, theme);
    let background = resolved(cell.background, theme.background, theme);

    let (letter, behind) = if cell.attributes.has(Attributes::INVERSE) {
        (background, foreground)
    } else {
        (foreground, background)
    };

    Ink {
        letter: if cell.attributes.has(Attributes::HIDDEN) {
            behind
        } else {
            letter
        },
        behind,
    }
}

fn resolved(colour: Colour, unless_said: Rgb, theme: &Theme) -> Rgb {
    match colour {
        Colour::Default => unless_said,
        Colour::Indexed(index) => theme.indexed(index),
        Colour::Direct(colour) => colour,
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::Rgb;
    use vibeterm_theme::{Catalog, DEFAULT};
    use vibeterm_vt::{Attributes, Cell, Colour};

    use super::{Ink, inked};

    #[test]
    fn a_cell_takes_from_the_theme_what_it_does_not_say_itself() {
        let catalog = Catalog::shipped();
        let theme = catalog.theme(DEFAULT).unwrap();

        let plain = Cell::default();
        let coloured = Cell {
            foreground: Colour::Indexed(2),
            background: Colour::Direct(Rgb::new(1, 2, 3)),
            ..plain
        };

        assert_eq!(
            inked(&plain, theme),
            Ink {
                letter: theme.foreground,
                behind: theme.background
            }
        );
        assert_eq!(
            inked(&coloured, theme),
            Ink {
                letter: theme.normal[2],
                behind: Rgb::new(1, 2, 3)
            }
        );
    }

    #[test]
    fn an_inverse_cell_swaps_its_colours_and_a_hidden_one_has_no_letter() {
        let catalog = Catalog::shipped();
        let theme = catalog.theme(DEFAULT).unwrap();

        let inverse = Cell {
            attributes: Attributes::INVERSE,
            ..Cell::default()
        };
        let hidden = Cell {
            attributes: Attributes::INVERSE | Attributes::HIDDEN,
            ..Cell::default()
        };

        assert_eq!(
            inked(&inverse, theme),
            Ink {
                letter: theme.background,
                behind: theme.foreground
            }
        );
        assert_eq!(inked(&hidden, theme).letter, theme.foreground);
    }
}
