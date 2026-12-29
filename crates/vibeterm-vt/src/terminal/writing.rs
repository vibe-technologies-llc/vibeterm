use std::{mem, ops::Range};

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
use vibeterm_core::Position;

use super::Terminal;
use crate::{
    Cell, Span,
    charset::Charset,
    parser::length_of_plain_text,
    screen::{Cursor, Margins},
    width::{is_apart, is_half_a_flag, width_of},
};

const MOST_JOINED: usize = 64;
const FEWEST_LINES: usize = 8;
const SHORTEST_LINE: usize = 2;
const SHOWN_AS_AN_EMOJI: char = '\u{fe0f}';

impl Terminal {
    pub(super) fn write(&mut self, run: &str) {
        let is_plain = self.screen().cursor.charset() == Charset::Ascii && !self.modes.inserts;
        let is_simple = is_plain && !self.screen().cursor.pen.writes_more();

        if is_plain && run.is_ascii() {
            if !run.is_empty() {
                self.write_plain(run.as_bytes());
            }

            return;
        }

        let mut rest = run;
        let mut follows_one_apart = false;

        while let Some(letter) = rest.chars().next() {
            let taken = if !is_simple {
                0
            } else if !self.modes.by_grapheme {
                self.write_run(rest, |letter| !is_half_a_flag(letter))
            } else if follows_one_apart {
                self.write_run(rest, is_apart)
            } else {
                0
            };

            follows_one_apart = taken > 0 || is_apart(letter);

            if taken > 0 {
                rest = &rest[taken..];
            } else {
                self.write_letter(letter);
                rest = &rest[letter.len_utf8()..];
            }
        }
    }

    fn write_run(&mut self, run: &str, is_alone: impl Fn(char) -> bool) -> usize {
        let begins_a_run = run
            .chars()
            .next()
            .is_some_and(|letter| is_alone(letter) && width_of(letter) > Some(0));

        if !begins_a_run {
            return 0;
        }

        self.wrap_if_due();

        let right = self.right_edge();
        let screen = self.screen_mut();
        let Position { row, column } = screen.cursor.at;

        let (taken, after) = screen.grid.row_mut(row).write_run(
            column,
            run,
            right + 1,
            &screen.cursor.pen,
            is_alone,
        );

        if taken > 0 {
            screen.cursor.at.column = after.min(right);
            screen.cursor.wraps_next = after > right;
            self.last_letter = run[..taken].chars().next_back();
        }

        taken
    }

    fn write_plain(&mut self, mut letters: &[u8]) {
        self.last_letter = letters.last().copied().map(char::from);

        while let Some(last) = letters.last() {
            self.wrap_if_due();

            let right = self.right_edge();
            let wraps = self.modes.wraps;
            let screen = self.screen_mut();
            let Position { row, column } = screen.cursor.at;

            let room = usize::from(right + 1 - column);
            let taken = room.min(letters.len());

            screen
                .grid
                .row_mut(row)
                .write_plain(column, &letters[..taken], &screen.cursor.pen);

            if taken < room {
                screen.cursor.at.column += taken as u16;
                return;
            }

            screen.cursor.at.column = right;
            screen.cursor.wraps_next = true;

            if !wraps {
                screen
                    .grid
                    .row_mut(row)
                    .write_plain(right, &[*last], &screen.cursor.pen);

                return;
            }

            letters = &letters[taken..];
        }
    }

    pub(super) fn write_letter(&mut self, letter: char) {
        let letter = self.screen().cursor.charset().drawn(letter);

        let Some(width) = width_of(letter) else {
            return;
        };

        if self.joined_to_the_last(letter, width) {
            return;
        }

        if width == 0 {
            return;
        }

        self.last_letter = Some(letter);
        self.wrap_if_due();

        let wide = width > 1;
        let mut right = self.right_edge();

        if wide && right == self.left_edge() {
            return;
        }

        if wide && self.screen().cursor.at.column == right {
            if self.modes.wraps {
                self.leave_the_last_cell();
                self.wrap();
                right = self.right_edge();
            } else {
                self.screen_mut().cursor.at.column -= 1;
            }
        }

        let inserts = self.modes.inserts;
        let screen = self.screen_mut();
        let Position { row, column } = screen.cursor.at;

        let row = screen.grid.row_mut(row);

        if inserts {
            row.insert(column, 1 + u16::from(wide), right + 1, Cell::default());
        }

        row.write(column, letter, wide, &screen.cursor.pen);

        let after = column + 1 + u16::from(wide);

        screen.cursor.at.column = after.min(right);
        screen.cursor.wraps_next = after > right;
    }

    fn joined_to_the_last(&mut self, letter: char, width: usize) -> bool {
        let by_grapheme = self.modes.by_grapheme;
        let is_flag = is_half_a_flag(letter);

        if width > 0 && !by_grapheme && !is_flag {
            return false;
        }

        let Some(at) = self.last_written() else {
            return false;
        };

        let screen = self.screen_mut();
        let row = screen.grid.whole_row(at.row);
        let cell = row.cells()[usize::from(at.column)];

        if width == 0 && !by_grapheme {
            screen
                .grid
                .row_mut(at.row)
                .join(at.column, letter, MOST_JOINED);

            return true;
        }

        let mut cluster = String::from(cell.letter);

        if let Some(more) = row.more(at.column) {
            cluster.push_str(&more.joined);
        }

        if is_flag && !(is_half_a_flag(cell.letter) && cluster.chars().count() == 1) {
            return false;
        }

        cluster.push(letter);

        if cluster.graphemes(true).count() > 1 {
            return false;
        }

        let is_wider = cell.span == Span::One && cluster.width() > 1;

        screen
            .grid
            .row_mut(at.row)
            .join(at.column, letter, MOST_JOINED);

        if is_wider && (width > 0 || letter == SHOWN_AS_AN_EMOJI) {
            self.widen(at);
        }

        true
    }

    fn widen(&mut self, at: Position) {
        let right = self.right_edge();
        let screen = self.screen_mut();

        if at.column >= right {
            return;
        }

        let row = screen.grid.row_mut(at.row);
        let more = row.more(at.column).cloned();
        let letter = row.cells()[usize::from(at.column)].letter;

        row.write(at.column, letter, true, &screen.cursor.pen);

        if let Some(more) = more {
            row.keep_more(at.column, more);
        }

        let after = at.column + 2;

        screen.cursor.at.column = after.min(right);
        screen.cursor.wraps_next = after > right;
    }

    fn last_written(&self) -> Option<Position> {
        let screen = self.screen();
        let mut at = screen.cursor.at;

        if !screen.cursor.wraps_next {
            at.column = at.column.checked_sub(1)?;
        }

        let cells = screen.grid.row(at.row);

        if cells[usize::from(at.column)].span == Span::SecondHalf {
            at.column = at.column.checked_sub(1)?;
        }

        Some(at)
    }

    fn leave_the_last_cell(&mut self) {
        let screen = self.screen_mut();
        let Position { row, column } = screen.cursor.at;

        let row = screen.grid.row_mut(row);

        row.leave_for_the_next_row(column);
    }

    fn wrap_if_due(&mut self) {
        if self.screen().cursor.wraps_next && self.modes.wraps {
            self.wrap();
        }
    }

    fn wrap(&mut self) {
        let last = self.settings.size.rows.get() - 1;
        let bottom = self.margins.bottom;
        let is_whole = self.has_whole_rows();
        let left = self.left_edge();
        let screen = self.screen_mut();
        let row = screen.cursor.at.row;

        if is_whole && (row < last || row == bottom) {
            screen.grid.row_mut(row).goes_on = true;
        }

        screen.cursor.at.column = left;
        screen.cursor.wraps_next = false;
        self.go_down_or_scroll();
    }

    pub(super) fn has_whole_rows(&self) -> bool {
        self.margins.left == 0 && self.margins.right + 1 == self.settings.size.columns.get()
    }

    pub(super) fn right_edge(&self) -> u16 {
        if self.screen().cursor.at.column <= self.margins.right {
            self.margins.right
        } else {
            self.settings.size.columns.get() - 1
        }
    }

    pub(super) fn left_edge(&self) -> u16 {
        if self.screen().cursor.at.column >= self.margins.left {
            self.margins.left
        } else {
            0
        }
    }

    pub(super) fn blank(&self) -> Cell {
        Cell::blank_on(self.screen().cursor.pen.background)
    }

    pub(super) fn go_down_or_scroll(&mut self) {
        let at = self.screen().cursor.at;
        let is_within = (self.margins.left..=self.margins.right).contains(&at.column);

        self.screen_mut().cursor.wraps_next = false;

        if at.row == self.margins.bottom {
            if is_within {
                self.scroll_off(1);
            }
        } else if at.row + 1 < self.settings.size.rows.get() {
            self.screen_mut().cursor.at.row += 1;
        }
    }

    pub(super) fn go_up_or_scroll(&mut self) {
        let at = self.screen().cursor.at;
        let is_within = (self.margins.left..=self.margins.right).contains(&at.column);

        self.screen_mut().cursor.wraps_next = false;

        if at.row == self.margins.top {
            if is_within {
                self.scroll_down(self.margins.top, 1);
            }
        } else if at.row > 0 {
            self.screen_mut().cursor.at.row -= 1;
        }
    }

    pub(super) fn skim(&mut self, bytes: &[u8]) -> usize {
        let Margins { top, bottom, .. } = self.margins;
        let columns = usize::from(self.settings.size.columns.get());

        let shown = usize::from(bottom - top);

        if bytes.len() < SHORTEST_LINE * FEWEST_LINES.max(2 * shown) || !self.can_skim() {
            return 0;
        }

        let mut lines = mem::take(&mut self.skimmed);
        let mut read = 0;

        lines.clear();

        loop {
            let end = read + length_of_plain_text(&bytes[read..]);

            if end - read > columns || !bytes[end..].starts_with(b"\r\n") {
                break;
            }

            lines.push(read..end);
            read = end + 2;
        }

        let is_worth_it = lines.len() >= FEWEST_LINES.max(2 * shown);

        if is_worth_it {
            self.take_lines(bytes, &lines, shown);
        }

        self.skimmed = lines;

        if is_worth_it { read } else { 0 }
    }

    fn can_skim(&self) -> bool {
        let Cursor { at, pen, .. } = &self.screen().cursor;

        at.row == self.margins.bottom
            && self.margins.top < self.margins.bottom
            && at.column == 0
            && self.has_whole_rows()
            && self.screen().cursor.charset() == Charset::Ascii
            && !self.modes.inserts
            && pen.is_plain()
            && self.placements.is_empty()
            && self.grid().whole_row(at.row).is_as_new()
    }

    fn take_lines(&mut self, bytes: &[u8], lines: &[Range<usize>], shown: usize) {
        let (passed, last) = lines.split_at(lines.len() - shown);

        self.scroll_off(shown as u16);

        if self.keeps_what_scrolls_off() {
            self.history.push_lines(bytes, passed);
            self.stay_where_scrolled_to(passed.len());
        }

        let top = self.margins.top;
        let screen = self.screen_mut();

        for (row, line) in (top..).zip(last) {
            screen
                .grid
                .row_mut(row)
                .write_plain(0, &bytes[line.clone()], &screen.cursor.pen);
        }

        if let Some(written) = lines.iter().rfind(|line| !line.is_empty()) {
            self.last_letter = Some(char::from(bytes[written.end - 1]));
        }
    }

    fn keeps_what_scrolls_off(&self) -> bool {
        self.margins.top == 0
            && self.has_whole_rows()
            && !self.is_alternate
            && self.settings.scrollback_lines > 0
    }

    pub(super) fn scroll_off(&mut self, count: u16) {
        let Margins { top, bottom, .. } = self.margins;

        if !self.keeps_what_scrolls_off() {
            self.scroll_up(top, count);
            return;
        }

        let blank = self.blank();
        let count = count.min(bottom + 1);

        self.scroll_into_history(bottom, count);
        self.main.grid.scroll_up(top..=bottom, count, blank);
    }

    pub(super) fn scroll_up(&mut self, top: u16, count: u16) {
        let blank = self.blank();
        let bottom = self.margins.bottom;
        let count = count.min(bottom - top + 1);

        if count == 0 {
            return;
        }

        if !self.has_whole_rows() {
            let columns = self.margins.left..self.margins.right + 1;

            self.screen_mut()
                .grid
                .scroll_columns_up(top..=bottom, columns, count, blank);

            return;
        }

        self.move_lines(top..=bottom, -i64::from(count));
        self.screen_mut().grid.scroll_up(top..=bottom, count, blank);
    }

    pub(super) fn scroll_down(&mut self, top: u16, count: u16) {
        let blank = self.blank();
        let bottom = self.margins.bottom;
        let count = count.min(bottom - top + 1);

        if count == 0 {
            return;
        }

        if self.has_whole_rows() {
            self.move_lines(top..=bottom, i64::from(count));
            self.screen_mut()
                .grid
                .scroll_down(top..=bottom, count, blank);
        } else {
            let columns = self.margins.left..self.margins.right + 1;

            self.screen_mut()
                .grid
                .scroll_columns_down(top..=bottom, columns, count, blank);
        }
    }

    fn scroll_into_history(&mut self, bottom: u16, count: u16) {
        let last = self.settings.size.rows.get() - 1;

        if bottom < last {
            self.shift_lines_below(bottom, i64::from(count));
        }

        for row in 0..count {
            self.history.push(self.main.grid.row_mut(row));
        }

        self.stay_where_scrolled_to(usize::from(count));
    }

    fn stay_where_scrolled_to(&mut self, count: usize) {
        if self.offset > 0 {
            self.offset = (self.offset + count).min(self.history.len());
            self.is_all_changed = true;
        }

        self.forget_what_left_the_history();
    }
}
