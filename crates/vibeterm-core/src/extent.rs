use std::num::{NonZeroU16, NonZeroU32};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellSize {
    pub width: NonZeroU32,
    pub height: NonZeroU32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub row: u16,
    pub column: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSize {
    pub columns: NonZeroU16,
    pub rows: NonZeroU16,
}

impl GridSize {
    pub const CLASSIC: Self = Self {
        columns: NonZeroU16::new(80).unwrap(),
        rows: NonZeroU16::new(24).unwrap(),
    };

    pub fn fitting(area: PixelSize, cell: CellSize) -> Self {
        Self {
            columns: whole_cells(area.width, cell.width),
            rows: whole_cells(area.height, cell.height),
        }
    }

    pub fn in_pixels(self, cell: CellSize) -> PixelSize {
        PixelSize {
            width: u32::from(self.columns.get()).saturating_mul(cell.width.get()),
            height: u32::from(self.rows.get()).saturating_mul(cell.height.get()),
        }
    }

    pub fn cells(self) -> usize {
        usize::from(self.columns.get()) * usize::from(self.rows.get())
    }

    pub fn holds(self, position: Position) -> bool {
        position.column < self.columns.get() && position.row < self.rows.get()
    }
}

fn whole_cells(length: u32, cell: NonZeroU32) -> NonZeroU16 {
    let whole = u16::try_from(length / cell).unwrap_or(u16::MAX);

    NonZeroU16::new(whole).unwrap_or(NonZeroU16::MIN)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use super::{CellSize, GridSize, PixelSize, Position};

    const CELL: CellSize = CellSize {
        width: NonZeroU32::new(9).unwrap(),
        height: NonZeroU32::new(20).unwrap(),
    };

    #[test]
    fn a_window_holds_the_whole_cells_that_fit_in_it() {
        let exact = GridSize::CLASSIC.in_pixels(CELL);
        let with_a_rest = PixelSize {
            width: exact.width + 8,
            height: exact.height + 19,
        };

        assert_eq!(GridSize::fitting(exact, CELL), GridSize::CLASSIC);
        assert_eq!(GridSize::fitting(with_a_rest, CELL), GridSize::CLASSIC);
    }

    #[test]
    fn a_window_smaller_than_a_cell_still_holds_one() {
        let grid = GridSize::fitting(PixelSize::default(), CELL);

        assert_eq!(grid.cells(), 1);
        assert!(grid.holds(Position { row: 0, column: 0 }));
        assert!(!grid.holds(Position { row: 0, column: 1 }));
    }
}
