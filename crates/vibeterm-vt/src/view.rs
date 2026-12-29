use std::ops::Range;

use vibeterm_core::{CellSize, GridSize, Position};
use vibeterm_image::Place;

use crate::{Colours, Row, terminal::Shown};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Block,
    Beam,
    Underline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CursorSeen {
    pub at: Position,
    pub shape: CursorShape,
    pub is_wide: bool,
    pub blinks: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Selected,
    Found,
    FoundHere,
    Pointed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Highlight {
    pub columns: Range<u16>,
    pub reason: Reason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Held {
    pub place: Place,
    pub column: u16,
    pub count: u16,
}

#[derive(Clone, Debug, Default)]
pub struct RowSeen {
    pub row: Row,
    pub highlights: Vec<Highlight>,
    pub has_changed: bool,
    pub(crate) held: Vec<Held>,
}

#[derive(Clone, Debug)]
pub struct View {
    pub size: GridSize,
    pub cell: CellSize,
    pub rows: Vec<RowSeen>,
    pub cursor: Option<CursorSeen>,
    pub colours: Colours,
    pub is_inverse: bool,
    pub pictures: Vec<Shown>,
    pub lines_above: usize,
    pub lines_kept: usize,
    pub(crate) is_new: bool,
}

impl View {
    pub fn new(size: GridSize, cell: CellSize) -> Self {
        Self {
            size,
            cell,
            rows: Vec::new(),
            cursor: None,
            colours: Colours::default(),
            is_inverse: false,
            pictures: Vec::new(),
            lines_above: 0,
            lines_kept: 0,
            is_new: true,
        }
    }

    pub fn look_again_at_all(&mut self) {
        self.is_new = true;
    }
}
