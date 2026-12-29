use vibeterm_core::Rgb;
use vibeterm_vt::{RowSeen, View};

use crate::inked::{inked, screen_ground};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edges {
    pub above: Vec<Rgb>,
    pub below: Vec<Rgb>,
    pub left: Vec<Rgb>,
    pub right: Vec<Rgb>,
}

impl Edges {
    pub fn of(view: &View) -> Option<Self> {
        if !view.is_alternate {
            return None;
        }

        let rows = view.rows.get(..usize::from(view.size.rows.get()))?;
        let last_column = usize::from(view.size.columns.get()) - 1;

        let across = |seen: &RowSeen| -> Vec<Rgb> {
            (0..=last_column)
                .map(|column| colour_beside(view, seen, column))
                .collect()
        };
        let down = |column: usize| -> Vec<Rgb> {
            rows.iter()
                .map(|seen| colour_beside(view, seen, column))
                .collect()
        };

        let edges = Self {
            above: across(rows.first()?),
            below: across(rows.last()?),
            left: down(0),
            right: down(last_column),
        };
        let ground = screen_ground(view);

        let is_seen = edges.all().any(|colour| *colour != ground);

        is_seen.then_some(edges)
    }

    fn all(&self) -> impl Iterator<Item = &Rgb> {
        [&self.above, &self.below, &self.left, &self.right]
            .into_iter()
            .flatten()
    }
}

pub fn runs_of(colours: &[Rgb]) -> impl Iterator<Item = (usize, usize, Rgb)> {
    let mut start = 0;

    colours.chunk_by(|one, next| one == next).map(move |run| {
        let first = start;

        start += run.len();

        (first, run.len(), run[0])
    })
}

fn colour_beside(view: &View, seen: &RowSeen, column: usize) -> Rgb {
    let cells = seen.row.cells();
    let behind = |column: usize| {
        cells
            .get(column)
            .map(|cell| inked(cell, &view.colours, view.is_inverse).behind)
    };
    let shared = |column: usize| {
        behind(column).filter(|own| {
            behind(column + 1) == Some(*own) || column > 0 && behind(column - 1) == Some(*own)
        })
    };

    (0..cells.len())
        .find_map(|away| {
            shared(column + away).or_else(|| column.checked_sub(away).and_then(shared))
        })
        .or_else(|| behind(column))
        .unwrap_or_else(|| screen_ground(view))
}
