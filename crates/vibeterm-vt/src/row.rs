use std::{collections::BTreeMap, ops::Range};

use unicode_width::UnicodeWidthChar;

use crate::{
    More, Pen,
    cell::{BLANK, Cell, Span},
    terminal::is_half_a_flag,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ended {
    pub code: i32,
    pub tenths: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Marks {
    steps: u8,
    ended: Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Running,
    WentWell,
    Failed,
}

impl Marks {
    pub const PROMPT: Self = Self::step(1);
    pub const OUTPUT: Self = Self::step(1 << 1);
    pub const WENT_WELL: Self = Self::step(1 << 2);
    pub const FAILED: Self = Self::step(1 << 3);
    pub const RUNNING: Self = Self::step(1 << 4);

    const HOW: u8 = Self::WENT_WELL.steps | Self::FAILED.steps | Self::RUNNING.steps;

    const fn step(steps: u8) -> Self {
        Self {
            steps,
            ended: Ended { code: 0, tenths: 0 },
        }
    }

    pub const fn ended(ended: Ended) -> Self {
        Self {
            steps: if ended.code == 0 {
                Self::WENT_WELL.steps
            } else {
                Self::FAILED.steps
            },
            ended,
        }
    }

    pub const fn has(self, other: Self) -> bool {
        self.steps & other.steps == other.steps
    }

    pub const fn add(&mut self, other: Self) {
        self.steps |= other.steps;

        if other.steps & Self::HOW != 0 {
            self.ended = other.ended;
        }
    }

    pub const fn end_with(&mut self, how: Self) {
        self.steps = self.steps & !Self::HOW | how.steps;
        self.ended = how.ended;
    }

    pub const fn outcome(self) -> Option<Outcome> {
        if self.has(Self::FAILED) {
            Some(Outcome::Failed)
        } else if self.has(Self::WENT_WELL) {
            Some(Outcome::WentWell)
        } else if self.has(Self::RUNNING) {
            Some(Outcome::Running)
        } else {
            None
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Row {
    pub(crate) cells: Vec<Cell>,
    pub(crate) more: BTreeMap<u16, More>,
    pub(crate) goes_on: bool,
    pub(crate) marks: Marks,
}

impl Clone for Row {
    fn clone(&self) -> Self {
        Self {
            cells: self.cells.clone(),
            more: self.more.clone(),
            goes_on: self.goes_on,
            marks: self.marks,
        }
    }

    fn clone_from(&mut self, other: &Self) {
        self.cells.clone_from(&other.cells);
        self.more.clone_from(&other.more);
        self.goes_on = other.goes_on;
        self.marks = other.marks;
    }
}

impl Row {
    pub fn blank(columns: usize) -> Self {
        Self {
            cells: vec![Cell::default(); columns],
            more: BTreeMap::new(),
            goes_on: false,
            marks: Marks::default(),
        }
    }

    pub fn cells(&self) -> &[Cell] {
        &self.cells
    }

    pub fn goes_on(&self) -> bool {
        self.goes_on
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.marks.outcome()
    }

    pub fn is_a_prompt(&self) -> bool {
        self.marks.has(Marks::PROMPT)
    }

    pub fn ended(&self) -> Option<Ended> {
        self.outcome()
            .filter(|outcome| *outcome != Outcome::Running)
            .map(|_| self.marks.ended)
    }

    pub fn more(&self, column: u16) -> Option<&More> {
        self.cells
            .get(usize::from(column))
            .filter(|cell| cell.has_more)
            .and_then(|_| self.more.get(&column))
    }

    pub fn is_blank(&self) -> bool {
        self.used() == 0
    }

    pub fn used(&self) -> usize {
        self.cells
            .iter()
            .rposition(|cell| !cell.is_blank())
            .map_or(0, |last| last + 1)
    }

    pub fn text_in(&self, columns: Range<u16>) -> String {
        let mut text = String::new();

        for (column, cell) in (0..).zip(&self.cells) {
            if !columns.contains(&column) || matches!(cell.span, Span::SecondHalf) {
                continue;
            }

            if cell.span == Span::LeftForTheNextRow {
                continue;
            }

            text.push(cell.letter);

            if let Some(more) = self.more(column) {
                text.push_str(&more.joined);
            }
        }

        text
    }

    pub(crate) fn clear(&mut self, with: Cell) {
        self.cells.fill(with);
        self.more.clear();
        self.goes_on = false;
        self.marks = Marks::default();
    }

    pub(crate) fn fill(&mut self, columns: Range<u16>, with: Cell) {
        self.part_wide_letters_at(columns.start);
        self.part_wide_letters_at(columns.end);
        self.forget_more_in(columns.clone());
        self.cells[as_places(&columns)].fill(with);
    }

    pub(crate) fn fill_unprotected(&mut self, columns: Range<u16>, with: Cell) {
        for column in columns {
            let is_protected = self.cells[usize::from(column)]
                .attributes
                .has(crate::Attributes::PROTECTED);

            if !is_protected {
                self.fill(column..column + 1, with);
            }
        }
    }

    pub(crate) fn write_plain(&mut self, column: u16, letters: &[u8], pen: &Pen) {
        let end = column + letters.len() as u16;
        let columns = column..end;

        self.part_wide_letters_at(column);
        self.part_wide_letters_at(end);
        self.forget_more_in(columns.clone());

        let mut cell = pen.cell(BLANK, Span::One);

        for (place, letter) in self.cells[as_places(&columns)].iter_mut().zip(letters) {
            cell.letter = char::from(*letter);
            *place = cell;
        }

        if pen.writes_more() {
            for column in columns {
                self.keep_more(column, pen.more());
            }
        }
    }

    pub(crate) fn write_run(
        &mut self,
        column: u16,
        run: &str,
        end: u16,
        pen: &Pen,
    ) -> (usize, u16) {
        self.part_wide_letters_at(column);

        let blank = pen.cell(BLANK, Span::One);
        let last = usize::from(end);

        let mut place = usize::from(column);
        let mut taken = 0;

        for letter in run.chars() {
            let width = match letter {
                ' '..='~' => 1,
                _ if is_half_a_flag(letter) => break,

                _ => match letter.width() {
                    Some(width @ 1..=2) => width,
                    _ => break,
                },
            };

            if place + width > last {
                break;
            }

            self.cells[place] = Cell { letter, ..blank };

            if width == 2 {
                self.cells[place].span = Span::Two;
                self.cells[place + 1] = Cell {
                    span: Span::SecondHalf,
                    ..blank
                };
            }

            place += width;
            taken += letter.len_utf8();
        }

        if let Some(after) = self.cells.get_mut(place)
            && place > usize::from(column)
            && after.span == Span::SecondHalf
        {
            *after = Cell::blank_on(after.background);
            self.more.remove(&(place as u16));
        }

        self.forget_more_in(column..place as u16);
        (taken, place as u16)
    }

    pub(crate) fn write(&mut self, column: u16, letter: char, wide: bool, pen: &Pen) {
        let end = column + 1 + u16::from(wide);

        self.part_wide_letters_at(column);
        self.part_wide_letters_at(end);
        self.forget_more_in(column..end);

        let first = usize::from(column);

        if wide {
            self.cells[first] = pen.cell(letter, Span::Two);
            self.cells[first + 1] = pen.cell(BLANK, Span::SecondHalf);
        } else {
            self.cells[first] = pen.cell(letter, Span::One);
        }

        if pen.writes_more() {
            self.keep_more(column, pen.more());

            if wide {
                self.keep_more(column + 1, pen.more());
            }
        }
    }

    pub(crate) fn join(&mut self, column: u16, letter: char, most: usize) {
        let cell = &mut self.cells[usize::from(column)];

        cell.has_more = true;

        let more = self.more.entry(column).or_default();

        if more.joined.len() + letter.len_utf8() <= most {
            more.joined.push(letter);
        }
    }

    pub(crate) fn insert(&mut self, column: u16, count: u16, end: u16, with: Cell) {
        let count = count.min(end - column);

        self.part_wide_letters_at(column);
        self.part_wide_letters_at(end - count);
        self.part_wide_letters_at(end);

        self.cells[as_places(&(column..end))].rotate_right(usize::from(count));
        self.move_more(column..end, |place| {
            Some(place + count).filter(|place| *place < end)
        });
        self.fill(column..column + count, with);
    }

    pub(crate) fn delete(&mut self, column: u16, count: u16, end: u16, with: Cell) {
        let count = count.min(end - column);

        self.part_wide_letters_at(column);
        self.part_wide_letters_at(column + count);
        self.part_wide_letters_at(end);

        self.cells[as_places(&(column..end))].rotate_left(usize::from(count));
        self.move_more(column..end, |place| {
            place.checked_sub(count).filter(|place| *place >= column)
        });
        self.fill(end - count..end, with);
    }

    pub(crate) fn resize(&mut self, columns: usize) {
        if columns < self.cells.len() {
            self.part_wide_letters_at(columns as u16);
            self.more.split_off(&(columns as u16));
        }

        self.cells.resize(columns, Cell::default());
    }

    pub(crate) fn swap_columns(&mut self, other: &mut Self, columns: Range<u16>) {
        for row in [&mut *self, &mut *other] {
            row.part_wide_letters_at(columns.start);
            row.part_wide_letters_at(columns.end);
        }

        let places = as_places(&columns);

        self.cells[places.clone()].swap_with_slice(&mut other.cells[places]);

        for column in columns {
            let ours = self.more.remove(&column);
            let theirs = other.more.remove(&column);

            if let Some(more) = theirs {
                self.more.insert(column, more);
            }

            if let Some(more) = ours {
                other.more.insert(column, more);
            }
        }
    }

    pub(crate) fn keep_more(&mut self, column: u16, more: More) {
        self.cells[usize::from(column)].has_more = true;
        self.more.insert(column, more);
    }

    fn forget_more_in(&mut self, columns: Range<u16>) {
        if !self.more.is_empty() {
            self.more.retain(|column, _| !columns.contains(column));
        }
    }

    fn move_more(&mut self, columns: Range<u16>, moved: impl Fn(u16) -> Option<u16>) {
        if self.more.is_empty() {
            return;
        }

        self.more = std::mem::take(&mut self.more)
            .into_iter()
            .filter_map(|(column, more)| {
                if columns.contains(&column) {
                    moved(column).map(|column| (column, more))
                } else {
                    Some((column, more))
                }
            })
            .collect();
    }

    fn part_wide_letters_at(&mut self, column: u16) {
        let place = usize::from(column);

        if self
            .cells
            .get(place)
            .is_none_or(|cell| cell.span != Span::SecondHalf)
        {
            return;
        }

        for (column, half) in [(column.saturating_sub(1), place - 1), (column, place)] {
            self.cells[half] = Cell::blank_on(self.cells[half].background);
            self.more.remove(&column);
        }
    }
}

fn as_places(columns: &Range<u16>) -> Range<usize> {
    usize::from(columns.start)..usize::from(columns.end)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::Row;
    use crate::{Cell, Link, Pen, Span};

    const COLUMNS: u16 = 8;

    fn of(text: &str) -> Row {
        let mut row = Row::blank(usize::from(COLUMNS));

        row.write_plain(0, text.as_bytes(), &Pen::default());
        row
    }

    fn text(row: &Row) -> String {
        row.text_in(0..COLUMNS)
    }

    fn linked() -> Pen {
        Pen {
            link: Some(Arc::new(Link {
                id: None,
                address: "https://example.org".to_owned(),
            })),
            ..Pen::default()
        }
    }

    #[test]
    fn what_is_written_over_half_of_a_wide_letter_takes_the_other_half_with_it() {
        for column in [2, 3] {
            let mut row = of("abcdefgh");

            row.write(2, '漢', true, &Pen::default());

            assert_eq!(text(&row), "ab漢efgh");

            row.write_plain(column, b"x", &Pen::default());

            assert!(row.cells().iter().all(|cell| cell.span == Span::One));
            assert_eq!(
                text(&row).trim_end().chars().filter(|x| *x == 'x').count(),
                1
            );
            assert_eq!(text(&row).len(), usize::from(COLUMNS));
        }
    }

    #[test]
    fn what_joins_a_letter_moves_and_goes_with_it() {
        let mut row = of("abcdefgh");

        row.join(4, '\u{301}', 16);
        row.insert(1, 2, COLUMNS, Cell::default());

        assert_eq!(text(&row), "a  bcde\u{301}f");

        row.delete(0, 3, COLUMNS, Cell::default());

        assert_eq!(text(&row), "bcde\u{301}f   ");

        row.fill(3..4, Cell::default());

        assert_eq!(text(&row), "bcd f   ");
        assert!(row.more.is_empty());
    }

    #[test]
    fn letters_joined_past_the_most_are_dropped() {
        let mut row = of("a");

        for _ in 0..100 {
            row.join(0, '\u{301}', 8);
        }

        assert_eq!(row.more(0).unwrap().joined.len(), 8);
    }

    #[test]
    fn a_link_covers_each_cell_it_was_written_with() {
        let mut row = of("abcdefgh");

        row.write_plain(1, b"xy", &linked());

        let is_linked = |column| row.more(column).is_some_and(|more| more.link.is_some());

        assert!(!is_linked(0));
        assert!(is_linked(1));
        assert!(is_linked(2));
        assert!(!is_linked(3));
    }

    #[test]
    fn a_narrower_row_drops_a_wide_letter_cut_in_two() {
        let mut row = of("abcdefgh");

        row.write(3, '漢', true, &Pen::default());
        row.resize(4);

        assert_eq!(row.text_in(0..4), "abc ");
    }
}
