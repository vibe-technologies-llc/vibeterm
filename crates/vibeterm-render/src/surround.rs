use vibeterm_core::Rgb;
use vibeterm_vt::View;

use crate::inked::{inked, screen_ground};

const ROWS_LOOKED_AT: usize = 16;

pub struct Surround {
    columns: Vec<Rgb>,
}

impl Surround {
    pub fn of(view: &View) -> Option<Self> {
        if !view.is_alternate {
            return None;
        }

        let rows = view.rows.get(..usize::from(view.size.rows.get()))?;
        let within = if rows.len() > 4 {
            &rows[1..rows.len() - 1]
        } else {
            rows
        };
        let step = within.len().div_ceil(ROWS_LOOKED_AT).max(1);

        let ground = screen_ground(view);
        let mut found = Vec::with_capacity(ROWS_LOOKED_AT);

        let columns: Vec<Rgb> = (0..usize::from(view.size.columns.get()))
            .map(|column| {
                found.clear();
                found.extend(within.iter().step_by(step).map(|seen| {
                    seen.row.cells().get(column).map_or(ground, |cell| {
                        inked(cell, &view.colours, view.is_inverse).behind
                    })
                }));

                commonest(&found).unwrap_or(ground)
            })
            .collect();
        let columns = without_loners(&columns);

        columns
            .iter()
            .any(|colour| *colour != ground)
            .then_some(Self { columns })
    }

    pub fn left(&self) -> Option<Rgb> {
        self.columns.first().copied()
    }

    pub fn right(&self) -> Option<Rgb> {
        self.columns.last().copied()
    }

    pub fn runs(&self) -> impl Iterator<Item = (usize, usize, Rgb)> {
        let mut start = 0;

        self.columns
            .chunk_by(|one, next| one == next)
            .map(move |run| {
                let first = start;

                start += run.len();

                (first, run.len(), run[0])
            })
    }
}

fn commonest(colours: &[Rgb]) -> Option<Rgb> {
    let mut best = None;
    let mut most = 0;

    for (place, colour) in colours.iter().enumerate() {
        if most >= colours.len() - place {
            break;
        }

        let count = colours[place..]
            .iter()
            .filter(|other| *other == colour)
            .count();

        if count > most {
            most = count;
            best = Some(*colour);
        }
    }

    best
}

fn without_loners(columns: &[Rgb]) -> Vec<Rgb> {
    let is_shared = |place: usize| {
        columns.get(place + 1) == Some(&columns[place])
            || place > 0 && columns[place - 1] == columns[place]
    };

    (0..columns.len())
        .map(|column| {
            (0..columns.len())
                .find_map(|away| {
                    [column.checked_sub(away), Some(column + away)]
                        .into_iter()
                        .flatten()
                        .find(|place| *place < columns.len() && is_shared(*place))
                })
                .map_or(columns[column], |place| columns[place])
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use vibeterm_core::Rgb;

    use super::{commonest, without_loners};

    const PAPER: Rgb = Rgb::new(40, 44, 52);
    const TREE: Rgb = Rgb::new(30, 30, 30);
    const LINE: Rgb = Rgb::new(9, 9, 9);

    #[test]
    fn the_colour_most_rows_have_is_taken_and_a_column_alone_goes_with_its_neighbours() {
        assert_eq!(commonest(&[LINE, PAPER, TREE, PAPER]), Some(PAPER));
        assert_eq!(commonest(&[]), None);
        assert_eq!(
            without_loners(&[TREE, TREE, LINE, PAPER, PAPER]),
            [TREE, TREE, TREE, PAPER, PAPER]
        );
        assert_eq!(without_loners(&[PAPER]), [PAPER]);
    }
}
