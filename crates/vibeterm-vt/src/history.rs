use std::collections::{BTreeMap, VecDeque};

use crate::{
    Attributes, Colour, More, Row,
    cell::{Cell, Span},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stretch {
    cells: u16,
    foreground: Colour,
    background: Colour,
    attributes: Attributes,
}

#[derive(Debug)]
pub struct Packed {
    letters: Box<str>,
    stretches: Box<[Stretch]>,
    spans: BTreeMap<u16, Span>,
    more: BTreeMap<u16, More>,
    used: u16,
    goes_on: bool,
}

impl Packed {
    pub fn of(row: &mut Row) -> Self {
        let used = row.used();
        let cells = &row.cells[..used];

        let mut letters = String::with_capacity(used);
        let mut stretches: Vec<Stretch> = Vec::with_capacity(1);
        let mut spans = BTreeMap::new();

        for (column, cell) in (0..).zip(cells) {
            letters.push(cell.letter);

            if cell.span != Span::One {
                spans.insert(column, cell.span);
            }

            match stretches.last_mut() {
                Some(last)
                    if last.foreground == cell.foreground
                        && last.background == cell.background
                        && last.attributes == cell.attributes =>
                {
                    last.cells += 1;
                }

                _ => stretches.push(Stretch {
                    cells: 1,
                    foreground: cell.foreground,
                    background: cell.background,
                    attributes: cell.attributes,
                }),
            }
        }

        Self {
            letters: letters.into_boxed_str(),
            stretches: stretches.into_boxed_slice(),
            spans,
            more: std::mem::take(&mut row.more),
            used: used as u16,
            goes_on: row.goes_on,
        }
    }

    pub fn unpack_into(&self, row: &mut Row, columns: usize) {
        row.cells.clear();
        row.more.clone_from(&self.more);
        row.goes_on = self.goes_on;

        let mut letters = self.letters.chars();

        for stretch in &self.stretches {
            for letter in letters.by_ref().take(usize::from(stretch.cells)) {
                row.cells.push(Cell {
                    letter,
                    foreground: stretch.foreground,
                    background: stretch.background,
                    attributes: stretch.attributes,
                    ..Cell::default()
                });
            }
        }

        for (column, span) in &self.spans {
            row.cells[usize::from(*column)].span = *span;
        }

        for column in self.more.keys() {
            if let Some(cell) = row.cells.get_mut(usize::from(*column)) {
                cell.has_more = true;
            }
        }

        row.resize(columns);
    }

    pub fn unpacked(&self, columns: usize) -> Row {
        let mut row = Row::default();

        self.unpack_into(&mut row, columns);
        row
    }

    pub fn goes_on(&self) -> bool {
        self.goes_on
    }

    pub fn used(&self) -> usize {
        usize::from(self.used)
    }
}

#[derive(Debug)]
pub struct History {
    rows: VecDeque<Packed>,
    most: usize,
    gone: u64,
}

impl History {
    pub fn keeping(most: usize) -> Self {
        Self {
            rows: VecDeque::new(),
            most,
            gone: 0,
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn first_line(&self) -> u64 {
        self.gone
    }

    pub fn end(&self) -> u64 {
        self.gone + self.rows.len() as u64
    }

    pub fn row(&self, line: u64) -> Option<&Packed> {
        let place = line.checked_sub(self.gone)?;

        self.rows.get(usize::try_from(place).ok()?)
    }

    pub fn keep_at_most(&mut self, most: usize) {
        self.most = most;
        self.drop_what_is_over();
    }

    pub fn push(&mut self, row: &mut Row) {
        self.push_packed(Packed::of(row));
    }

    pub fn push_packed(&mut self, row: Packed) {
        self.rows.push_back(row);
        self.drop_what_is_over();
    }

    pub fn clear(&mut self) {
        self.gone += self.rows.len() as u64;
        self.rows.clear();
    }

    pub fn take_all(&mut self) -> VecDeque<Packed> {
        std::mem::take(&mut self.rows)
    }

    fn drop_what_is_over(&mut self) {
        while self.rows.len() > self.most {
            self.rows.pop_front();
            self.gone += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{History, Packed};
    use crate::{Attributes, Colour, Pen, Row};

    const COLUMNS: usize = 20;

    fn colourful() -> Row {
        let mut row = Row::blank(COLUMNS);
        let red = Pen {
            foreground: Colour::Indexed(1),
            attributes: Attributes::BOLD,
            underline: Colour::Indexed(2),
            ..Pen::default()
        };

        row.write_plain(0, b"plain ", &Pen::default());
        row.write(6, '漢', true, &red);
        row.write_plain(8, b"red", &red);
        row.join(1, '\u{301}', 16);
        row.goes_on = true;
        row
    }

    #[test]
    fn a_row_comes_back_out_as_it_went_in() {
        let row = colourful();

        assert_eq!(Packed::of(&mut row.clone()).unpacked(COLUMNS), row);
        assert_eq!(
            Packed::of(&mut Row::blank(COLUMNS)).unpacked(COLUMNS),
            Row::blank(COLUMNS)
        );
    }

    #[test]
    fn a_line_keeps_its_number_when_those_before_it_are_dropped() {
        let mut history = History::keeping(3);

        for letter in b'a'..b'f' {
            let mut row = Row::blank(COLUMNS);

            row.write_plain(0, &[letter], &Pen::default());
            history.push(&mut row);
        }

        assert_eq!(history.len(), 3);
        assert_eq!((history.first_line(), history.end()), (2, 5));
        assert!(history.row(1).is_none());
        assert_eq!(history.row(4).unwrap().unpacked(COLUMNS).text_in(0..1), "e");

        history.clear();

        assert_eq!((history.first_line(), history.end()), (5, 5));
    }
}
