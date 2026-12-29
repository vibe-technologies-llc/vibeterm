use std::{
    collections::VecDeque,
    mem,
    ops::{Range, RangeInclusive},
};

use vibeterm_core::{GridSize, Position};

use crate::{Cell, Row};

#[derive(Clone, Debug)]
pub struct Grid {
    size: GridSize,
    rows: VecDeque<Row>,
    damaged: Vec<bool>,
}

impl Grid {
    pub fn new(size: GridSize) -> Self {
        let columns = usize::from(size.columns.get());

        Self::of(
            size,
            (0..size.rows.get()).map(|_| Row::blank(columns)).collect(),
        )
    }

    pub(crate) fn of(size: GridSize, rows: VecDeque<Row>) -> Self {
        Self {
            size,
            damaged: vec![true; rows.len()],
            rows,
        }
    }

    pub fn size(&self) -> GridSize {
        self.size
    }

    pub fn row(&self, row: u16) -> &[Cell] {
        self.rows.get(usize::from(row)).map_or(&[], Row::cells)
    }

    pub fn whole_row(&self, row: u16) -> &Row {
        &self.rows[usize::from(row)]
    }

    pub fn row_mut(&mut self, row: u16) -> &mut Row {
        self.damaged[usize::from(row)] = true;
        &mut self.rows[usize::from(row)]
    }

    pub fn cell_mut(&mut self, position: Position) -> Option<&mut Cell> {
        if !self.size.holds(position) {
            return None;
        }

        self.row_mut(position.row)
            .cells
            .get_mut(usize::from(position.column))
    }

    pub fn damage_all(&mut self) {
        self.damaged.fill(true);
    }

    pub fn damage(&mut self, rows: RangeInclusive<u16>) {
        self.damaged[usize::from(*rows.start())..=usize::from(*rows.end())].fill(true);
    }

    pub fn take_damage(&mut self) -> Vec<u16> {
        (0..)
            .zip(&mut self.damaged)
            .filter_map(|(row, damaged)| mem::take(damaged).then_some(row))
            .collect()
    }

    pub(crate) fn take_row_damage(&mut self, row: u16) -> bool {
        mem::take(&mut self.damaged[usize::from(row)])
    }

    pub fn scroll_up(&mut self, rows: RangeInclusive<u16>, count: u16, with: Cell) {
        let (places, count) = self.scrolled(&rows, count);

        if places.len() == self.rows.len() {
            self.rows.rotate_left(count);
        } else {
            for place in places.start..places.end - count {
                self.rows.swap(place, place + count);
            }
        }

        for row in self.rows.range_mut(places.end - count..places.end) {
            row.clear(with);
        }
    }

    pub fn scroll_down(&mut self, rows: RangeInclusive<u16>, count: u16, with: Cell) {
        let (places, count) = self.scrolled(&rows, count);

        if places.len() == self.rows.len() {
            self.rows.rotate_right(count);
        } else {
            for place in (places.start + count..places.end).rev() {
                self.rows.swap(place, place - count);
            }
        }

        for row in self.rows.range_mut(places.start..places.start + count) {
            row.clear(with);
        }
    }

    pub fn scroll_columns_up(
        &mut self,
        rows: RangeInclusive<u16>,
        columns: Range<u16>,
        count: u16,
        with: Cell,
    ) {
        let (places, count) = self.scrolled(&rows, count);

        for place in places.start..places.end - count {
            self.swap_columns(place, place + count, columns.clone());
        }

        for row in self.rows.range_mut(places.end - count..places.end) {
            row.fill(columns.clone(), with);
        }
    }

    pub fn scroll_columns_down(
        &mut self,
        rows: RangeInclusive<u16>,
        columns: Range<u16>,
        count: u16,
        with: Cell,
    ) {
        let (places, count) = self.scrolled(&rows, count);

        for place in (places.start + count..places.end).rev() {
            self.swap_columns(place - count, place, columns.clone());
        }

        for row in self.rows.range_mut(places.start..places.start + count) {
            row.fill(columns.clone(), with);
        }
    }

    pub fn cut_to(&mut self, size: GridSize) {
        let columns = usize::from(size.columns.get());
        let rows = usize::from(size.rows.get());

        for row in &mut self.rows {
            row.resize(columns);
        }

        self.rows.resize_with(rows, || Row::blank(columns));
        self.size = size;
        self.damaged = vec![true; rows];
    }

    pub(crate) fn into_rows(self) -> VecDeque<Row> {
        self.rows
    }

    fn scrolled(&mut self, rows: &RangeInclusive<u16>, count: u16) -> (Range<usize>, usize) {
        let places = usize::from(*rows.start())..usize::from(*rows.end()) + 1;
        let count = usize::from(count).min(places.len());

        self.damage(rows.clone());

        (places, count)
    }

    fn swap_columns(&mut self, above: usize, below: usize, columns: Range<u16>) {
        let mut row = mem::take(&mut self.rows[above]);

        row.swap_columns(&mut self.rows[below], columns);
        self.rows[above] = row;
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{GridSize, Position};

    use super::Grid;
    use crate::{Cell, Pen};

    fn lettered() -> Grid {
        let mut grid = Grid::new(GridSize::CLASSIC);

        for row in 0..24 {
            let letter = b'a' + row as u8;

            grid.row_mut(row)
                .write_plain(0, &[letter; 4], &Pen::default());
        }

        grid.take_damage();
        grid
    }

    fn column(grid: &Grid, column: usize) -> String {
        (0..24).map(|row| grid.row(row)[column].letter).collect()
    }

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

    #[test]
    fn a_region_scrolls_and_the_rows_around_it_stay() {
        let mut grid = lettered();

        grid.scroll_up(2..=5, 2, Cell::default());

        assert_eq!(column(&grid, 0), "abef  ghijklmnopqrstuvwx");
        assert_eq!(grid.take_damage(), [2, 3, 4, 5]);

        grid.scroll_down(1..=4, 1, Cell::default());

        assert_eq!(column(&grid, 0), "a bef ghijklmnopqrstuvwx");
        assert_eq!(grid.take_damage(), [1, 2, 3, 4]);
    }

    #[test]
    fn a_whole_screen_scrolls_by_more_than_it_holds_and_is_blank() {
        let mut grid = lettered();

        grid.scroll_up(0..=23, 1, Cell::default());

        assert_eq!(column(&grid, 0), "bcdefghijklmnopqrstuvwx ");

        grid.scroll_down(0..=23, 2, Cell::default());

        assert_eq!(column(&grid, 0), "  bcdefghijklmnopqrstuvw");

        grid.scroll_up(0..=23, 900, Cell::default());

        assert_eq!(column(&grid, 0).trim(), "");
    }

    #[test]
    fn columns_scroll_and_those_beside_them_stay() {
        let mut grid = lettered();

        grid.scroll_columns_up(0..=2, 1..3, 1, Cell::default());

        assert_eq!(column(&grid, 0), column(&lettered(), 0));
        assert_eq!(&column(&grid, 1)[..4], "bc d");
        assert_eq!(&column(&grid, 3)[..4], "abcd");

        grid.scroll_columns_down(0..=2, 1..3, 1, Cell::default());

        assert_eq!(&column(&grid, 2)[..4], " bcd");
    }
}
