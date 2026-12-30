use std::mem;

use super::Terminal;
use crate::{
    Colour, Pen,
    history::{Gathered, Style},
    parser::{
        ESCAPE, Parameters, Skimmed, as_letters, length_before_a_control, length_of_plain_text,
    },
    screen::{Cursor, Margins},
    width::{Widths, is_apart, is_half_a_flag},
};

const FEWEST_ROWS: usize = 8;
const MOST_ROWS: usize = 1 << 12;
const SHORTEST_LINE: usize = 2;
const BETWEEN_LINES_NOTED: usize = 8;

#[derive(Debug, Default)]
pub struct Skimming {
    gathered: Gathered,
    lines: Vec<Line>,
    parameters: Parameters,
}

#[derive(Clone, Copy, Debug)]
struct Line {
    begins: usize,
    rows_before: usize,
    style: Style,
    last_letter: Option<char>,
}

#[derive(Clone, Copy, Debug)]
struct Ground<'a> {
    columns: u16,
    tab_stops: &'a [bool],
    wraps: bool,
    by_grapheme: bool,
}

struct Reading<'a> {
    ground: Ground<'a>,
    gathered: &'a mut Gathered,
    parameters: &'a mut Parameters,
    pen: Pen,
    style: Style,
    last_letter: &'a mut Option<char>,
}

impl Terminal {
    pub(super) fn skim(&mut self, bytes: &[u8]) -> Skimmed {
        let Margins { top, bottom, .. } = self.margins;

        let shown = usize::from(bottom - top);
        let fewest = FEWEST_ROWS.max(2 * shown);

        if bytes.len() < SHORTEST_LINE * fewest || !self.can_skim() {
            return Skimmed::default();
        }

        let mut skimming = mem::take(&mut self.skimming);

        let looked_at = self.look_through(bytes, &mut skimming);
        let rows = skimming.gathered.len();
        let taken = if rows >= fewest {
            self.pass_all_but(rows - shown, &skimming)
        } else {
            0
        };

        self.skimming = skimming;

        Skimmed { taken, looked_at }
    }

    fn can_skim(&self) -> bool {
        let Cursor { at, pen, .. } = &self.screen().cursor;

        at.row == self.margins.bottom
            && self.margins.top < self.margins.bottom
            && at.column == 0
            && self.has_whole_rows()
            && self.writes_letters_as_they_are()
            && is_simple(pen)
            && self.placements.is_empty()
            && self.grid().whole_row(at.row).is_as_new()
    }

    fn look_through(&self, bytes: &[u8], into: &mut Skimming) -> usize {
        let Skimming {
            gathered,
            lines,
            parameters,
        } = into;
        let pen = self.screen().cursor.pen.clone();

        gathered.begin_again();
        lines.clear();

        let mut last_letter = self.last_letter;

        let mut reading = Reading {
            ground: Ground {
                columns: self.settings.size.columns.get(),
                tab_stops: &self.tab_stops,
                wraps: self.modes.wraps,
                by_grapheme: self.modes.by_grapheme,
            },
            gathered,
            parameters,
            style: Style::of_pen(&pen),
            pen,
            last_letter: &mut last_letter,
        };
        let mut read = 0;
        let mut next_line_noted = 0;

        loop {
            let rows_before = reading.gathered.len();

            if rows_before >= next_line_noted {
                next_line_noted = rows_before + BETWEEN_LINES_NOTED;
                lines.push(Line {
                    begins: read,
                    rows_before,
                    style: reading.style,
                    last_letter: *reading.last_letter,
                });
            }

            let (length, is_whole) = reading
                .lines_of_plain_text(&bytes[read..])
                .map_or_else(|| reading.line(&bytes[read..]), |length| (length, true));

            read += length;

            if !is_whole || reading.gathered.len() >= MOST_ROWS {
                return read;
            }
        }
    }

    fn pass_all_but(&mut self, most: usize, skimming: &Skimming) -> usize {
        let Margins { top, bottom, .. } = self.margins;
        let place = skimming
            .lines
            .partition_point(|line| line.rows_before <= most)
            - 1;
        let line = skimming.lines[place];

        if line.rows_before == 0 {
            return 0;
        }

        self.scroll_off(bottom - top);

        if self.keeps_what_scrolls_off() {
            self.history
                .push_gathered(&skimming.gathered, line.rows_before);
            self.stay_where_scrolled_to(line.rows_before);
        }

        let cursor = &mut self.screen_mut().cursor;

        cursor.at.row = top;
        line.style.wear(&mut cursor.pen);
        self.last_letter = line.last_letter;
        line.begins
    }
}

impl Reading<'_> {
    fn lines_of_plain_text(&mut self, bytes: &[u8]) -> Option<usize> {
        if self.style != Style::default() {
            return None;
        }

        let length =
            self.gathered
                .lines_of_plain_text(bytes, self.ground.columns, BETWEEN_LINES_NOTED);
        let last = bytes[..length]
            .iter()
            .rfind(|byte| !matches!(byte, b'\r' | b'\n'));

        if let Some(last) = last {
            *self.last_letter = Some(char::from(*last));
        }

        (length > 0).then_some(length)
    }

    fn line(&mut self, bytes: &[u8]) -> (usize, bool) {
        let mut read = 0;

        loop {
            let rest = &bytes[read..];
            let end = length_of_plain_text(rest);

            if end > 0 && !self.plain(&rest[..end]) {
                return (read, false);
            }

            read += end;

            let taken = match rest.get(end) {
                Some(b'\r') => {
                    let ends = rest[end..]
                        .iter()
                        .take_while(|byte| **byte == b'\r')
                        .count();

                    if rest.get(end + ends) != Some(&b'\n') || self.style.has_a_background() {
                        return (read, false);
                    }

                    self.gathered.end_the_row(false, self.ground.columns);
                    return (read + ends + 1, true);
                }

                Some(b'\t') => self.tab(),
                Some(&ESCAPE) => self.sequence(&rest[end..]),
                Some(byte) if !byte.is_ascii() => self.letters(&rest[end..]),
                _ => None,
            };

            let Some(taken) = taken else {
                return (read, false);
            };

            read += taken;
        }
    }

    fn plain(&mut self, mut letters: &[u8]) -> bool {
        *self.last_letter = letters.last().copied().map(char::from);

        while !letters.is_empty() {
            if !self.has_room_for(1) {
                return false;
            }

            let room = usize::from(self.ground.columns - self.gathered.cells());
            let (now, later) = letters.split_at(room.min(letters.len()));

            self.gathered.plain(now, self.style);
            letters = later;
        }

        true
    }

    fn letters(&mut self, bytes: &[u8]) -> Option<usize> {
        let length = length_before_a_control(bytes);
        let letters = as_letters(&bytes[..length]).ok()?;

        let Ground {
            columns,
            by_grapheme,
            ..
        } = self.ground;
        let widths = Widths::known();

        let width_of = |letter: char| {
            let is_alone = if by_grapheme {
                is_apart(letter)
            } else {
                !is_half_a_flag(letter)
            };

            widths
                .of(letter)
                .filter(|width| is_alone && (1..=2).contains(width))
                .map(|width| width as u16)
        };
        let mut taken = 0;

        while let Some(letter) = letters[taken..].chars().next() {
            if !self.has_room_for(width_of(letter)?) {
                return None;
            }

            taken += self
                .gathered
                .letters(&letters[taken..], columns, self.style, width_of);
        }

        *self.last_letter = letters.chars().next_back();
        Some(length)
    }

    fn has_room_for(&mut self, cells: u16) -> bool {
        let columns = self.ground.columns;

        if self.gathered.cells() + cells <= columns {
            return true;
        }

        if !self.ground.wraps || cells > columns || self.style.has_a_background() {
            return false;
        }

        if self.gathered.cells() < columns {
            self.gathered.leave_the_last_cell();
        }

        self.gathered.end_the_row(true, columns);
        true
    }

    fn tab(&mut self) -> Option<usize> {
        let Ground {
            columns, tab_stops, ..
        } = self.ground;
        let column = self.gathered.cells();

        if column >= columns {
            return None;
        }

        let next = (column + 1..columns - 1)
            .find(|column| tab_stops[usize::from(*column)])
            .unwrap_or(columns - 1);

        self.gathered.blanks(next.saturating_sub(column));
        Some(1)
    }

    fn sequence(&mut self, bytes: &[u8]) -> Option<usize> {
        const BEGINS: &[u8] = b"\x1b[";

        let said = bytes.strip_prefix(BEGINS)?;
        let read = self.parameters.read_again(said);

        let last = *said.get(read)?;
        let (column, columns) = (self.gathered.cells(), self.ground.columns);
        let count = self.parameters.count(0);

        match last {
            b'm' => {
                self.pen.change(self.parameters);
                self.style = Style::of_pen(&self.pen);

                if self.pen.writes_more() {
                    return None;
                }
            }

            b'K' if self.parameters.or(0, 0) == 0 && column < columns => {
                self.gathered.fill_the_rest(self.pen.background);
            }

            b'G' if column < columns && count > column => {
                self.gathered.blanks(count.min(columns) - 1 - column);
            }

            b'C' if column < columns => {
                self.gathered.blanks(count.min(columns - 1 - column));
            }

            _ => return None,
        }

        Some(BEGINS.len() + read + 1)
    }
}

fn is_simple(pen: &Pen) -> bool {
    pen.background == Colour::DEFAULT && !pen.writes_more()
}
