use std::{
    collections::{BTreeMap, VecDeque},
    mem, str,
};

use crate::{
    Colour, More, Row, Style,
    cell::{BLANK, Cell, Span},
    parser::length_of_plain_text,
    row::Marks,
};

const PAGE: usize = 1 << 16;
const LONGEST_CELL: usize = 5;
const FEW_CELLS: usize = 16;
const WIDE: char = '\u{1}';
const SECOND_HALF: char = '\u{2}';
const LEFT_FOR_THE_NEXT_ROW: char = '\u{3}';

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stretch {
    style: Style,
    cells: u16,
}

#[derive(Clone, Debug, Default)]
struct Beside {
    more: BTreeMap<u16, More>,
    marks: Marks,
}

#[derive(Clone, Copy, Debug)]
struct Place {
    page: u32,
    letters: u32,
    length: u32,
    stretches: u32,
    stretch_count: u16,
    used: u16,
    is_plain: bool,
    goes_on: bool,
    has_beside: bool,
}

#[derive(Debug, Default)]
struct Page {
    letters: Vec<u8>,
    stretches: Vec<Stretch>,
}

#[derive(Debug, Default)]
struct Letters {
    room: Vec<u8>,
    length: usize,
}

#[derive(Debug, Default)]
pub struct Gathered {
    letters: Letters,
    stretches: Vec<Stretch>,
    rows: Vec<Place>,
    letters_begin: usize,
    stretches_begin: usize,
    stretch_begins: u16,
    cells: u16,
    style: Style,
    fill: Style,
    has_other_letters: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Packed<'a> {
    place: Place,
    letters: &'a [u8],
    stretches: &'a [Stretch],
    beside: Option<&'a Beside>,
}

#[derive(Debug)]
pub struct History {
    rows: VecDeque<Place>,
    beside: VecDeque<(u64, Beside)>,
    pages: VecDeque<Page>,
    first_page: u32,
    spare: Option<Page>,
    most: usize,
    gone: u64,
    failed: VecDeque<u64>,
}

impl Stretch {
    fn of(cells: usize, style: Style) -> Self {
        Self {
            style,
            cells: cells as u16,
        }
    }
}

impl Page {
    fn begin_again(&mut self) {
        self.letters.clear();
        self.stretches.clear();
    }

    fn has_room_for(&self, cells: usize) -> bool {
        self.letters.is_empty() || self.letters.len() + cells * LONGEST_CELL <= PAGE
    }

    fn take(&mut self, row: &Row, used: usize) -> bool {
        let cells = &row.cells()[..used];

        if row.has_styles() {
            self.take_styles(cells);
        }

        self.take_letters(cells, !row.has_other_letters())
    }

    fn take_styles(&mut self, cells: &[Cell]) {
        for stretch in cells.chunk_by(Cell::wears_the_same_as) {
            let style = stretch[0].style();
            let is_the_whole_row = stretch.len() == cells.len();

            if !is_the_whole_row || style != Style::DEFAULT {
                self.stretches.push(Stretch::of(stretch.len(), style));
            }
        }
    }

    fn take_letters(&mut self, cells: &[Cell], is_known_plain: bool) -> bool {
        let is_plain = is_known_plain
            || cells.iter().fold(true, |is_plain, cell| {
                is_plain & cell.letter.is_ascii() & (cell.span == Span::One)
            });

        if is_plain {
            let letters = cells.iter().map(|cell| cell.letter as u8);

            if cells.len() < FEW_CELLS {
                letters.for_each(|letter| self.letters.push(letter));
            } else {
                self.letters.extend(letters);
            }

            return true;
        }

        let mut end = self.letters.len();

        self.letters.resize(end + cells.len() * LONGEST_CELL, 0);

        for cell in cells {
            let Some(room) = self.letters[end..].first_chunk_mut::<LONGEST_CELL>() else {
                break;
            };

            if cell.span == Span::One {
                let (bytes, length) = in_bytes(cell.letter);

                room[..4].copy_from_slice(&bytes);
                end += length;
                continue;
            }

            end += match cell.span {
                Span::Two => {
                    let (bytes, length) = in_bytes(cell.letter);

                    room[0] = WIDE as u8;
                    room[1..].copy_from_slice(&bytes);
                    1 + length
                }

                Span::One | Span::SecondHalf => {
                    room[0] = SECOND_HALF as u8;
                    1
                }

                Span::LeftForTheNextRow => {
                    room[0] = LEFT_FOR_THE_NEXT_ROW as u8;
                    1
                }
            };
        }

        self.letters.truncate(end);
        false
    }
}

impl Place {
    fn letters_end(&self) -> usize {
        self.letters as usize + self.length as usize
    }

    fn stretches_end(&self) -> usize {
        self.stretches as usize + usize::from(self.stretch_count)
    }
}

impl Letters {
    fn written(&self) -> &[u8] {
        &self.room[..self.length]
    }

    fn with_room_for(&mut self, more: usize) -> &mut [u8] {
        let needed = self.length + more;

        if self.room.len() < needed {
            self.room.resize(needed.next_power_of_two(), 0);
        }

        &mut self.room
    }

    fn extend(&mut self, letters: &[u8]) {
        let begins = self.length;
        let ends = begins + letters.len();

        self.with_room_for(letters.len())[begins..ends].copy_from_slice(letters);
        self.length = ends;
    }

    fn extend_with_blanks(&mut self, count: usize) {
        let begins = self.length;
        let ends = begins + count;

        self.with_room_for(count)[begins..ends].fill(BLANK as u8);
        self.length = ends;
    }
}

impl Gathered {
    pub fn begin_again(&mut self) {
        self.letters.length = 0;
        self.stretches.clear();
        self.rows.clear();
        self.begin_a_row();
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn cells(&self) -> u16 {
        self.cells
    }

    pub fn lines_of_plain_text(&mut self, bytes: &[u8], columns: u16, most: usize) -> usize {
        const ENDS: &[u8] = b"\r\n";

        let begun = self.letters.length;
        let stretches = self.stretches.len() as u32;
        let mut read = 0;

        for _ in 0..most {
            let rest = &bytes[read..];
            let length = length_of_plain_text(rest);

            if length > usize::from(columns) || !rest[length..].starts_with(ENDS) {
                break;
            }

            let used = rest[..length]
                .iter()
                .rposition(|letter| *letter != BLANK as u8)
                .map_or(0, |last| last + 1);

            self.rows.push(Place {
                page: 0,
                letters: (begun + read) as u32,
                length: used as u32,
                stretches,
                stretch_count: 0,
                used: used as u16,
                is_plain: true,
                goes_on: false,
                has_beside: false,
            });
            read += length + ENDS.len();
        }

        self.letters.extend(&bytes[..read]);
        self.letters_begin = self.letters.length;
        read
    }

    pub fn plain(&mut self, letters: &[u8], style: Style) {
        self.go_on_in(style);
        self.letters.extend(letters);
        self.cells += letters.len() as u16;
    }

    pub fn letters(
        &mut self,
        letters: &str,
        columns: u16,
        style: Style,
        width_of: impl Fn(char) -> Option<u16>,
    ) -> usize {
        self.go_on_in(style);
        self.has_other_letters = true;

        let mut taken = 0;
        let mut end = self.letters.length;

        let room = self
            .letters
            .with_room_for(letters.len() + usize::from(columns) + LONGEST_CELL);

        for letter in letters.chars() {
            let Some(width) = width_of(letter).filter(|width| self.cells + width <= columns) else {
                break;
            };
            let Some(room) = room[end..].first_chunk_mut::<{ LONGEST_CELL + 1 }>() else {
                break;
            };
            let (bytes, length) = in_bytes(letter);

            if width == 1 {
                room[..4].copy_from_slice(&bytes);
                end += length;
            } else {
                room[0] = WIDE as u8;
                room[1..5].copy_from_slice(&bytes);
                room[1 + length] = SECOND_HALF as u8;
                end += length + 2;
            }

            self.cells += width;
            taken += length;
        }

        self.letters.length = end;
        taken
    }

    pub fn leave_the_last_cell(&mut self) {
        self.go_on_in(Style::DEFAULT);
        self.has_other_letters = true;
        self.letters.extend(&[LEFT_FOR_THE_NEXT_ROW as u8]);
        self.cells += 1;
    }

    pub fn blanks(&mut self, count: u16) {
        self.go_on_in(self.fill);
        self.letters.extend_with_blanks(usize::from(count));
        self.cells += count;
    }

    pub fn fill_the_rest(&mut self, background: Colour) {
        self.fill = Style::on(background);
    }

    pub fn end_the_row(&mut self, goes_on: bool, columns: u16) {
        if self.fill != Style::DEFAULT {
            self.blanks(columns - self.cells);
        }

        if self.style == Style::DEFAULT {
            let written = usize::from(self.cells - self.stretch_begins);
            let blanks = self
                .letters
                .written()
                .iter()
                .rev()
                .take(written)
                .take_while(|letter| **letter == BLANK as u8)
                .count();

            self.letters.length -= blanks;
            self.cells -= blanks as u16;
        }

        if self.style != Style::DEFAULT || self.stretches.len() > self.stretches_begin {
            self.end_the_stretch();
        }

        self.rows.push(Place {
            page: 0,
            letters: self.letters_begin as u32,
            length: (self.letters.length - self.letters_begin) as u32,
            stretches: self.stretches_begin as u32,
            stretch_count: (self.stretches.len() - self.stretches_begin) as u16,
            used: self.cells,
            is_plain: !self.has_other_letters,
            goes_on,
            has_beside: false,
        });
        self.begin_a_row();
    }

    fn begin_a_row(&mut self) {
        self.letters_begin = self.letters.length;
        self.stretches_begin = self.stretches.len();
        self.stretch_begins = 0;
        self.cells = 0;
        self.style = Style::DEFAULT;
        self.fill = Style::DEFAULT;
        self.has_other_letters = false;
    }

    fn go_on_in(&mut self, style: Style) {
        if style != self.style {
            self.end_the_stretch();
            self.style = style;
        }
    }

    fn end_the_stretch(&mut self) {
        if self.cells > self.stretch_begins {
            let cells = usize::from(self.cells - self.stretch_begins);

            self.stretches.push(Stretch::of(cells, self.style));
            self.stretch_begins = self.cells;
        }
    }
}

impl<'a> Packed<'a> {
    pub fn unpack_into(&self, row: &mut Row, columns: usize) {
        row.empty();
        row.goes_on = self.place.goes_on;
        row.marks = self.marks();

        let whole = [Stretch::of(self.used(), Style::DEFAULT)];
        let stretches = if self.stretches.is_empty() {
            &whole
        } else {
            self.stretches
        };

        if self.place.is_plain {
            let mut letters = self.letters;

            for stretch in stretches {
                let style = stretch.style;
                let (written, rest) = letters.split_at(usize::from(stretch.cells));

                row.extend(
                    written
                        .iter()
                        .map(|letter| style.cell(char::from(*letter), Span::One)),
                );
                letters = rest;
            }
        } else {
            let mut letters = str::from_utf8(self.letters).unwrap_or_default().chars();

            for stretch in stretches {
                let style = stretch.style;

                row.extend((0..stretch.cells).map(|_| next_cell(&mut letters, style)));
            }
        }

        row.resize(columns);

        if let Some(beside) = self.beside {
            for (column, more) in &beside.more {
                if usize::from(*column) < columns {
                    row.keep_more(*column, more.clone());
                }
            }
        }
    }

    pub fn unpacked(&self, columns: usize) -> Row {
        let mut row = Row::default();

        self.unpack_into(&mut row, columns);
        row
    }

    pub fn plain_text(&self, columns: usize) -> Option<&'a str> {
        let is_whole = !self.place.goes_on || self.used() == columns;
        let has_nothing_joined = self.beside.is_none_or(|beside| beside.more.is_empty());

        (self.place.is_plain && is_whole && has_nothing_joined)
            .then(|| str::from_utf8(self.letters).ok())
            .flatten()
    }

    pub fn goes_on(&self) -> bool {
        self.place.goes_on
    }

    pub fn marks(&self) -> Marks {
        self.beside.map_or(Marks::default(), |beside| beside.marks)
    }

    pub fn used(&self) -> usize {
        usize::from(self.place.used)
    }
}

impl History {
    pub fn keeping(most: usize) -> Self {
        Self {
            rows: VecDeque::new(),
            beside: VecDeque::new(),
            pages: VecDeque::new(),
            first_page: 0,
            spare: None,
            most,
            gone: 0,
            failed: VecDeque::new(),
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

    pub fn row(&self, line: u64) -> Option<Packed<'_>> {
        let index = usize::try_from(line.checked_sub(self.gone)?).ok()?;
        let place = *self.rows.get(index)?;

        let page = &self.pages[place.page.wrapping_sub(self.first_page) as usize];
        let letters = place.letters as usize;
        let stretches = place.stretches as usize;

        Some(Packed {
            place,
            letters: &page.letters[letters..letters + place.length as usize],
            stretches: &page.stretches[stretches..stretches + usize::from(place.stretch_count)],
            beside: if place.has_beside {
                self.beside_of(line)
            } else {
                None
            },
        })
    }

    pub fn end_the_last_prompt_with(&mut self, how: Marks) {
        let last = self
            .beside
            .iter_mut()
            .rev()
            .find(|(_, beside)| beside.marks.has(Marks::PROMPT));

        if let Some((line, beside)) = last {
            beside.marks.end_with(how);
            self.failed.retain(|failed| failed != line);

            if how.has(Marks::FAILED) {
                self.failed.push_back(*line);
            }
        }
    }

    pub fn last_marked_before(&self, end: u64, mark: Marks) -> Option<u64> {
        let until = self.beside.partition_point(|(line, _)| *line < end);

        self.beside
            .range(..until)
            .rev()
            .find(|(_, beside)| beside.marks.has(mark))
            .map(|(line, _)| *line)
    }

    pub fn failed(&self) -> impl DoubleEndedIterator<Item = u64> {
        self.failed.iter().copied()
    }

    pub fn keep_at_most(&mut self, most: usize) {
        self.most = most;
        self.drop_what_is_over();
    }

    pub fn push(&mut self, row: &mut Row) {
        let used = row.used();
        let goes_on = row.goes_on;
        let has_beside = !row.more.is_empty() || row.marks != Marks::default();

        if has_beside {
            let beside = Beside {
                more: mem::take(&mut row.more),
                marks: row.marks,
            };

            self.keep_beside(beside);
        }

        let number = self.page_with_room_for(used);
        let page = &mut self.pages[number.wrapping_sub(self.first_page) as usize];
        let letters = page.letters.len();
        let stretches = page.stretches.len();
        let is_plain = page.take(row, used);

        let place = Place {
            page: number,
            letters: letters as u32,
            length: (page.letters.len() - letters) as u32,
            stretches: stretches as u32,
            stretch_count: (page.stretches.len() - stretches) as u16,
            used: used as u16,
            is_plain,
            goes_on,
            has_beside,
        };

        self.rows.push_back(place);
        self.drop_what_is_over();
    }

    pub fn push_gathered(&mut self, gathered: &Gathered, count: usize) {
        let mut rows = &gathered.rows[..count];

        while let Some(first) = rows.first() {
            let number = self.page_with_room_for(usize::from(first.used));
            let page = &mut self.pages[number.wrapping_sub(self.first_page) as usize];
            let letters = page.letters.len() as u32;
            let stretches = page.stretches.len() as u32;
            let room = PAGE.saturating_sub(page.letters.len());

            let fitting = rows
                .partition_point(|row| row.letters_end() - first.letters as usize <= room)
                .max(1);
            let (taken, rest) = rows.split_at(fitting);

            let last = taken[fitting - 1];

            page.letters.extend_from_slice(
                &gathered.letters.written()[first.letters as usize..last.letters_end()],
            );
            page.stretches.extend_from_slice(
                &gathered.stretches[first.stretches as usize..last.stretches_end()],
            );

            self.rows.extend(taken.iter().map(|row| Place {
                page: number,
                letters: letters + row.letters - first.letters,
                stretches: stretches + row.stretches - first.stretches,
                ..*row
            }));
            self.drop_what_is_over();
            rows = rest;
        }
    }

    pub fn push_packed(&mut self, row: &Packed<'_>) {
        if let Some(beside) = row.beside {
            self.keep_beside(beside.clone());
        }

        let number = self.page_with_room_for(row.used());
        let page = &mut self.pages[number.wrapping_sub(self.first_page) as usize];

        let place = Place {
            page: number,
            letters: page.letters.len() as u32,
            stretches: page.stretches.len() as u32,
            ..row.place
        };

        page.letters.extend_from_slice(row.letters);
        page.stretches.extend_from_slice(row.stretches);
        self.rows.push_back(place);
        self.drop_what_is_over();
    }

    pub fn clear(&mut self) {
        *self = Self {
            gone: self.end(),
            ..Self::keeping(self.most)
        };
    }

    pub fn take_all(&mut self) -> Self {
        let fresh = Self {
            gone: self.gone,
            ..Self::keeping(self.most)
        };

        mem::replace(self, fresh)
    }

    pub fn take_last(&mut self, count: usize, columns: usize) -> VecDeque<Row> {
        let kept = self.rows.len().saturating_sub(count);
        let begins = self.gone + kept as u64;

        let taken = (begins..self.end())
            .filter_map(|line| self.row(line))
            .map(|row| row.unpacked(columns))
            .collect();

        if let Some(first) = self.rows.get(kept) {
            let place = first.page.wrapping_sub(self.first_page) as usize;

            self.pages.truncate(place + 1);
            self.pages[place].letters.truncate(first.letters as usize);
            self.pages[place]
                .stretches
                .truncate(first.stretches as usize);
        }

        self.rows.truncate(kept);
        self.failed.retain(|line| *line < begins);

        let beside = self.beside.partition_point(|(line, _)| *line < begins);

        self.beside.truncate(beside);
        taken
    }

    fn beside_of(&self, line: u64) -> Option<&Beside> {
        self.beside
            .binary_search_by_key(&line, |(line, _)| *line)
            .ok()
            .map(|index| &self.beside[index].1)
    }

    fn keep_beside(&mut self, beside: Beside) {
        let line = self.end();

        if beside.marks.has(Marks::FAILED) {
            self.failed.push_back(line);
        }

        self.beside.push_back((line, beside));
    }

    fn page_with_room_for(&mut self, cells: usize) -> u32 {
        if self
            .pages
            .back()
            .is_none_or(|page| !page.has_room_for(cells))
        {
            let page = self.spare.take().unwrap_or_else(|| Page {
                letters: Vec::with_capacity(PAGE),
                stretches: Vec::new(),
            });

            self.pages.push_back(page);
        }

        self.first_page.wrapping_add(self.pages.len() as u32 - 1)
    }

    fn has_a_page_left_behind(&self) -> bool {
        self.pages.len() > 1
            && self
                .rows
                .front()
                .is_none_or(|row| row.page != self.first_page)
    }

    fn drop_what_is_over(&mut self) {
        let over = self.rows.len().saturating_sub(self.most);

        if over > 0 {
            self.rows.drain(..over);
            self.gone += over as u64;
        }

        while self.has_a_page_left_behind()
            && let Some(mut page) = self.pages.pop_front()
        {
            page.begin_again();
            self.spare = Some(page);
            self.first_page = self.first_page.wrapping_add(1);
        }

        while self
            .beside
            .front()
            .is_some_and(|(line, _)| *line < self.gone)
        {
            self.beside.pop_front();
        }

        while self.failed.front().is_some_and(|line| *line < self.gone) {
            self.failed.pop_front();
        }
    }
}

fn in_bytes(letter: char) -> ([u8; 4], usize) {
    const FOLLOWS: u32 = 0x80;
    const SIX_BITS: u32 = 0x3f;

    let code = letter as u32;
    let last = FOLLOWS | code & SIX_BITS;
    let third = FOLLOWS | code >> 6 & SIX_BITS;
    let second = FOLLOWS | code >> 12 & SIX_BITS;

    let (packed, length) = match code {
        0..0x80 => (code, 1),
        0x80..0x800 => (0xc0 | code >> 6 | last << 8, 2),
        0x800..0x1_0000 => (0xe0 | code >> 12 | third << 8 | last << 16, 3),
        _ => (
            0xf0 | code >> 18 | second << 8 | third << 16 | last << 24,
            4,
        ),
    };

    (packed.to_le_bytes(), length)
}

fn next_cell(letters: &mut str::Chars<'_>, style: Style) -> Cell {
    match letters.next().unwrap_or(BLANK) {
        WIDE => style.cell(letters.next().unwrap_or(BLANK), Span::Two),
        SECOND_HALF => style.cell(BLANK, Span::SecondHalf),
        LEFT_FOR_THE_NEXT_ROW => style.cell(BLANK, Span::LeftForTheNextRow),
        letter => style.cell(letter, Span::One),
    }
}

#[cfg(test)]
mod tests {
    use super::{History, PAGE};
    use crate::{Attributes, Colour, Pen, Row, Style};

    const COLUMNS: usize = 20;

    fn colourful() -> Row {
        let mut row = Row::blank(COLUMNS);
        let red = Pen {
            style: Style::of(Colour::indexed(1), Colour::DEFAULT, Attributes::BOLD),
            underline: Colour::indexed(2),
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
        let mut history = History::keeping(9);
        let mut plain = Row::blank(COLUMNS);
        let mut cut = Row::blank(COLUMNS);

        plain.write_plain(3, b"plain", &Pen::default());
        cut.leave_for_the_next_row(COLUMNS as u16 - 1);

        let rows = [colourful(), Row::blank(COLUMNS), plain, cut];

        for row in &rows {
            history.push(&mut row.clone());
        }

        for (line, row) in (0..).zip(&rows) {
            assert_eq!(history.row(line).unwrap().unpacked(COLUMNS), *row);
        }

        let before = history.take_all();

        assert_eq!(history.len(), 0);

        for (line, row) in (0..).zip(&rows) {
            history.push_packed(&before.row(line).unwrap());

            assert_eq!(history.row(line).unwrap().unpacked(COLUMNS), *row);
        }
    }

    #[test]
    fn pages_are_used_again_once_their_rows_are_dropped() {
        for most in [0, 3, 1_000] {
            let mut history = History::keeping(most);
            let mut written = 0;

            while written < 8 * PAGE {
                let mut row = colourful();

                history.push(&mut row);
                written += COLUMNS;
            }

            let last = history.end() - 1;
            let row = history.row(last).map(|row| row.unpacked(COLUMNS));

            assert!(history.pages.len() <= 2, "{}", history.pages.len());
            assert_eq!(row, (most > 0).then(colourful));
        }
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
