use std::mem;

use vibeterm_core::{GridSize, Position};

use crate::Cell;

#[derive(Clone, Debug)]
pub struct Grid {
    size: GridSize,
    cells: Vec<Cell>,
    damaged: Vec<bool>,
}

impl Grid {
    pub fn new(size: GridSize) -> Self {
        Self {
            size,
            cells: vec![Cell::default(); size.cells()],
            damaged: vec![true; usize::from(size.rows.get())],
        }
    }

    pub fn size(&self) -> GridSize {
        self.size
    }

    pub fn row(&self, row: u16) -> &[Cell] {
        let columns = usize::from(self.size.columns.get());

        self.cells
            .chunks_exact(columns)
            .nth(usize::from(row))
            .unwrap_or_default()
    }

    pub fn cell_mut(&mut self, position: Position) -> Option<&mut Cell> {
        if !self.size.holds(position) {
            return None;
        }

        let row = usize::from(position.row);
        let columns = usize::from(self.size.columns.get());

        self.damaged[row] = true;
        self.cells
            .get_mut(row * columns + usize::from(position.column))
    }

    pub fn take_damage(&mut self) -> Vec<u16> {
        (0..)
            .zip(&mut self.damaged)
            .filter_map(|(row, damaged)| mem::take(damaged).then_some(row))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{GridSize, Position};

    use super::Grid;

    #[test]
    fn a_new_grid_is_wholly_damaged_and_then_only_where_written() {
        let mut grid = Grid::new(GridSize::CLASSIC);

        assert_eq!(grid.take_damage().len(), 24);
        assert_eq!(grid.take_damage(), []);

        let written = Position { row: 3, column: 79 };

        grid.cell_mut(written).unwrap().letter = 'v';

        assert_eq!(grid.take_damage(), [3]);
        assert_eq!(grid.row(3)[79].letter, 'v');
        assert_eq!(grid.row(4)[0].letter, ' ');
    }

    #[test]
    fn nothing_is_written_outside_the_grid() {
        let mut grid = Grid::new(GridSize::CLASSIC);

        grid.take_damage();

        assert!(grid.cell_mut(Position { row: 24, column: 0 }).is_none());
        assert!(grid.cell_mut(Position { row: 0, column: 80 }).is_none());
        assert!(grid.row(24).is_empty());
        assert_eq!(grid.take_damage(), []);
    }
}
