use std::{
    ops::Range,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

use vibeterm_core::{CellSize, GridSize, Position};
use vibeterm_image::Place;

use crate::{Colours, Ended, Row, terminal::Shown};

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandSeen {
    pub begins: u64,
    pub text: String,
    pub ended: Option<Ended>,
    pub(crate) output: u64,
}

#[derive(Clone, Debug)]
pub struct View {
    pub size: GridSize,
    pub cell: CellSize,
    pub rows: Vec<RowSeen>,
    pub cursor: Option<CursorSeen>,
    pub colours: Colours,
    pub is_inverse: bool,
    pub is_alternate: bool,
    pub pictures: Vec<Shown>,
    pub lines_above: f32,
    pub lines_kept: usize,
    pub failed: Vec<f32>,
    pub glides_at: Option<Instant>,
    pub shift: u32,
    pub is_moving: bool,
    pub first_line: u64,
    pub new_lines_below: usize,
    pub command: Option<CommandSeen>,
    pub(crate) glide: Glide,
    pub(crate) rows_above: u64,
    pub(crate) is_new: bool,
    pub id: u64,
    pub(crate) stands_in: Range<usize>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Glide {
    away: f64,
    last: Option<Instant>,
}

impl Glide {
    pub fn settle(&mut self) {
        *self = Self::default();
    }

    pub fn moved_by(&mut self, lines: f64, most: f64, now: Instant) -> f64 {
        const SLOWS_IN: f64 = 0.045;
        const FIRST_STEP: f64 = 0.008;
        const LONGEST_STEP: f64 = 0.05;
        const NEAR_ENOUGH: f64 = 0.03;

        self.away = (self.away - lines).clamp(-most, most);

        if self.away == 0.0 {
            self.last = None;
            return 0.0;
        }

        let step = self.last.map_or(FIRST_STEP, |last| {
            now.saturating_duration_since(last)
                .as_secs_f64()
                .min(LONGEST_STEP)
        });

        self.away *= (-step / SLOWS_IN).exp();
        self.last = Some(now);

        if self.away.abs() < NEAR_ENOUGH {
            self.settle();
        }

        self.away
    }
}

impl View {
    pub fn new(size: GridSize, cell: CellSize) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);

        Self {
            size,
            cell,
            rows: Vec::new(),
            cursor: None,
            colours: Colours::default(),
            is_inverse: false,
            is_alternate: false,
            pictures: Vec::new(),
            lines_above: 0.0,
            lines_kept: 0,
            failed: Vec::new(),
            glides_at: None,
            shift: 0,
            is_moving: false,
            first_line: 0,
            new_lines_below: 0,
            command: None,
            glide: Glide::default(),
            rows_above: 0,
            is_new: true,
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            stands_in: 0..0,
        }
    }

    pub fn look_again_at_all(&mut self) {
        self.is_new = true;
    }
}
