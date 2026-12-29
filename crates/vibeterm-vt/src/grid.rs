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
    rows: Vec<Row>,
    order: Vec<u16>,
    first: usize,
    damaged: Vec<bool>,
    is_all_damaged: bool,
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
            is_all_damaged: false,
            order: (0..size.rows.get()).collect(),
            first: 0,
            rows: rows.into(),
        }
    }

    pub fn size(&self) -> GridSize {
        self.size
    }

    pub fn row(&self, row: u16) -> &[Cell] {
        if row < self.size.rows.get() {
            self.whole_row(row).cells()
        } else {
            &[]
        }
    }

    pub fn whole_row(&self, row: u16) -> &Row {
        &self.rows[self.place_of(usize::from(row))]
    }

    pub fn row_mut(&mut self, row: u16) -> &mut Row {
        self.damaged[usize::from(row)] = true;
        self.at(usize::from(row))
    }

    pub fn cell_mut(&mut self, position: Position) -> Option<&mut Cell> {
        if !self.size.holds(position) {
            return None;
        }

        self.row_mut(position.row).cell_mut(position.column)
    }

    pub fn damage_all(&mut self) {
        self.is_all_damaged = true;
    }

    pub fn damage(&mut self, rows: RangeInclusive<u16>) {
        if rows == (0..=self.size.rows.get() - 1) {
            self.damage_all();
        } else {
            self.damaged[usize::from(*rows.start())..=usize::from(*rows.end())].fill(true);
        }
    }

    pub fn take_damage(&mut self) -> Vec<u16> {
        self.spread_the_damage();

        (0..)
            .zip(&mut self.damaged)
            .filter_map(|(row, damaged)| mem::take(damaged).then_some(row))
            .collect()
    }

    pub(crate) fn take_row_damage(&mut self, row: u16) -> bool {
        self.spread_the_damage();
        mem::take(&mut self.damaged[usize::from(row)])
    }

    fn spread_the_damage(&mut self) {
        if mem::take(&mut self.is_all_damaged) {
            self.damaged.fill(true);
        }
    }

    pub fn scroll_up(&mut self, rows: RangeInclusive<u16>, count: u16, with: Cell) {
        let (places, count) = self.scrolled(&rows, count);

        if places.len() == self.order.len() {
            self.first = self.wrapped(self.first + count);
        } else {
            self.in_order()[places.clone()].rotate_left(count);
        }

        for row in places.end - count..places.end {
            self.at(row).clear(with);
        }
    }

    pub fn scroll_down(&mut self, rows: RangeInclusive<u16>, count: u16, with: Cell) {
        let (places, count) = self.scrolled(&rows, count);

        if places.len() == self.order.len() {
            self.first = self.wrapped(self.first + self.order.len() - count);
        } else {
            self.in_order()[places.clone()].rotate_right(count);
        }

        for row in places.start..places.start + count {
            self.at(row).clear(with);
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

        for row in places.end - count..places.end {
            self.at(row).fill(columns.clone(), with);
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

        for row in places.start..places.start + count {
            self.at(row).fill(columns.clone(), with);
        }
    }

    pub fn cut_to(&mut self, size: GridSize) {
        let columns = usize::from(size.columns.get());
        let mut rows = self.take_rows();

        for row in &mut rows {
            row.resize(columns);
        }

        rows.resize_with(usize::from(size.rows.get()), || Row::blank(columns));
        *self = Self::of(size, rows);
    }

    pub(crate) fn into_rows(mut self) -> VecDeque<Row> {
        self.take_rows()
    }

    fn take_rows(&mut self) -> VecDeque<Row> {
        (0..self.order.len())
            .map(|row| mem::take(self.at(row)))
            .collect()
    }

    fn in_order(&mut self) -> &mut [u16] {
        self.order.rotate_left(mem::take(&mut self.first));
        &mut self.order
    }

    fn place_of(&self, row: usize) -> usize {
        usize::from(self.order[self.wrapped(self.first + row)])
    }

    fn wrapped(&self, place: usize) -> usize {
        place.checked_sub(self.order.len()).unwrap_or(place)
    }

    fn at(&mut self, row: usize) -> &mut Row {
        let place = self.place_of(row);

        &mut self.rows[place]
    }

    fn scrolled(&mut self, rows: &RangeInclusive<u16>, count: u16) -> (Range<usize>, usize) {
        let places = usize::from(*rows.start())..usize::from(*rows.end()) + 1;
        let count = usize::from(count).min(places.len());

        self.damage(rows.clone());

        (places, count)
    }

    fn swap_columns(&mut self, above: usize, below: usize, columns: Range<u16>) {
        let mut row = mem::take(self.at(above));

        row.swap_columns(self.at(below), columns);
        *self.at(above) = row;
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
