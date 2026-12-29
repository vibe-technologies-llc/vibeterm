use std::{mem, time::Instant};

use vibeterm_core::{Position, Rgb};
use vibeterm_image::sixel;

use super::Terminal;
use crate::{
    Attributes, Cell, Colour, ColourKind, CursorShape, Event, Modes, Pen, Row, Underline,
    charset::Charset,
    parser::Sequence,
    screen::{Cursor, Margins, Screen},
};

const NAME: &str = concat!("vibeterm ", env!("CARGO_PKG_VERSION"));
const MOST_TITLES: usize = 32;
const LEAVES_NOTHING: u16 = 2;
const NEVER_ON: u8 = 4;
const HIGHEST_KEYBOARD_FLAG: u16 = 0b1_1111;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Erased {
    Any,
    Unprotected,
}

impl Terminal {
    pub(super) fn do_control(&mut self, control: u8) {
        match control {
            0x07 => self.tell(Event::Rang),
            0x08 => self.go_back(1),
            b'\t' => self.go_to_tab_stop(1),
            b'\n' | 0x0b | 0x0c => self.line_feed(),
            b'\r' => self.return_carriage(),
            0x0e => self.screen_mut().cursor.set = 1,
            0x0f => self.screen_mut().cursor.set = 0,
            _ => {}
        }
    }

    pub(super) fn do_escape(&mut self, intermediates: &[u8], last: u8) {
        match (intermediates, last) {
            ([], b'7') => self.save_cursor(),
            ([], b'8') => self.restore_cursor(),
            ([], b'=') => self.modes.application_keypad = true,
            ([], b'>') => self.modes.application_keypad = false,
            ([], b'D') => self.go_down_or_scroll(),
            ([], b'M') => self.go_up_or_scroll(),
            ([], b'c') => self.reset(),
            ([], b'n') => self.screen_mut().cursor.set = 2,
            ([], b'o') => self.screen_mut().cursor.set = 3,
            ([], b'6') => self.go_back_a_column(),
            ([], b'9') => self.go_forward_a_column(),

            ([], b'E') => {
                self.return_carriage();
                self.go_down_or_scroll();
            }

            ([], b'H') => {
                let column = usize::from(self.cursor().column);

                self.tab_stops[column] = true;
            }

            ([], b'Z') => self.reply("\x1b[?62;4;22;52c"),
            ([b'#'], b'8') => self.fill_with_letters(),

            ([set @ (b'(' | b')' | b'*' | b'+')], last) => {
                let set = usize::from(set - b'(');

                self.screen_mut().cursor.sets[set] = Charset::designated_by(last);
            }

            _ => {}
        }
    }

    pub(super) fn do_sequence(&mut self, sequence: &Sequence) {
        let said = &sequence.parameters;
        let count = said.count(0);

        match (sequence.private, sequence.intermediates(), sequence.last) {
            (None, [], b'@') => self.insert_blanks(count),
            (None, [], b'A') => self.go_up(count),
            (None, [], b'B' | b'e') => self.go_down(count),
            (None, [], b'C' | b'a') => self.go_forward(count),
            (None, [], b'D') => self.go_back(count),

            (None, [], b'E') => {
                self.go_down(count);
                self.return_carriage();
            }

            (None, [], b'F') => {
                self.go_up(count);
                self.return_carriage();
            }

            (None, [], b'G' | b'`') => self.go_to_column(count - 1),
            (None, [], b'H' | b'f') => self.go_to(count - 1, said.count(1) - 1),
            (None, [], b'I') => self.go_to_tab_stop(count),
            (None, [], b'J') => self.erase_screen(said.or(0, 0), Erased::Any),
            (Some(b'?'), [], b'J') => self.erase_screen(said.or(0, 0), Erased::Unprotected),
            (None, [], b'K') => self.erase_row(said.or(0, 0), Erased::Any),
            (Some(b'?'), [], b'K') => self.erase_row(said.or(0, 0), Erased::Unprotected),
            (None, [], b'L') => self.insert_lines(count),
            (None, [], b'M') => self.delete_lines(count),
            (None, [], b'P') => self.delete_letters(count),
            (None, [], b'S') => self.scroll_off(count),
            (Some(b'?'), [], b'S') => self.tell_graphics(sequence),
            (None, [], b'T' | b'^') if said.len() < 2 => self.scroll_down(self.margins.top, count),
            (None, [], b'X') => self.erase_letters(count),
            (None, [], b'Z') => self.go_back_to_tab_stop(count),
            (None, [], b'b') => self.repeat_the_last(count),
            (None, [], b'c') if said.or(0, 0) == 0 => self.reply("\x1b[?62;4;22;52c"),
            (Some(b'>'), [], b'c') if said.or(0, 0) == 0 => self.reply("\x1b[>1;10;0c"),

            (Some(b'='), [], b'c') if said.or(0, 0) == 0 => {
                self.reply("\x1bP!|00000000\x1b\\");
            }

            (None, [], b'd') => self.go_to_row(count - 1),
            (None, [], b'g') => self.clear_tab_stops(said.or(0, 0)),
            (None, [], b'h' | b'l') => self.set_modes(sequence),
            (Some(b'?'), [], b'h' | b'l') => self.set_private_modes(sequence),
            (Some(b'?'), [], b's') => self.save_modes(sequence),
            (Some(b'?'), [], b'r') => self.restore_modes(sequence),
            (None, [b'$'], b'p') => self.tell_mode(said.or(0, 0)),
            (Some(b'?'), [b'$'], b'p') => self.tell_private_mode(said.or(0, 0)),
            (None, [], b'm') => self.set_pen(sequence),
            (Some(b'>'), [], b'm') => self.set_other_keys(sequence),
            (Some(b'?'), [], b'm') => self.tell_other_keys(said.or(0, 0)),

            (Some(b'>'), [], b'n') if said.or(0, 0) == 4 => self.other_keys = 0,
            (None, [], b'n') => self.tell_status(said.or(0, 0)),
            (Some(b'?'), [], b'n') => self.tell_private_status(said.or(0, 0)),

            (Some(b'>'), [], b'q') if said.or(0, 0) == 0 => {
                self.reply(&format!("\x1bP>|{NAME}\x1b\\"));
            }

            (None, [b' '], b'q') => self.shape_cursor(said.or(0, 0)),
            (None, [b'"'], b'q') => self.protect(said.or(0, 0) == 1),
            (None, [b'!'], b'p') => self.reset_softly(),
            (None, [], b'r') => self.set_margins(said.or(0, 1), said.or(1, 0)),

            (None, [], b's') => {
                if self.modes.side_margins {
                    self.set_side_margins(said.or(0, 1), said.or(1, 0));
                } else if said.is_empty() {
                    self.save_cursor();
                }
            }

            (None, [], b'u') if said.is_empty() => self.restore_cursor(),

            (Some(b'?'), [], b'u') => {
                let flags = self.screen().keyboard_flags();

                self.reply(&format!("\x1b[?{flags}u"));
            }

            (Some(b'>'), [], b'u') => {
                let flags = (said.or(0, 0) & HIGHEST_KEYBOARD_FLAG) as u8;

                self.screen_mut().push_keyboard(flags);
            }

            (Some(b'<'), [], b'u') => self.screen_mut().pop_keyboard(count),

            (Some(b'='), [], b'u') => {
                let flags = (said.or(0, 0) & HIGHEST_KEYBOARD_FLAG) as u8;

                self.screen_mut().set_keyboard(flags, said.or(1, 1));
            }

            (None, [], b't') => self.do_window(sequence),
            (None, [b'\''], b'}') => self.insert_columns(count),
            (None, [b'\''], b'~') => self.delete_columns(count),
            (None, [b' '], b'@') => self.scroll_left(count),
            (None, [b' '], b'A') => self.scroll_right(count),
            _ => {}
        }
    }

    fn line_feed(&mut self) {
        if self.modes.line_feed_returns {
            self.return_carriage();
        }

        self.go_down_or_scroll();
    }

    fn return_carriage(&mut self) {
        let left = self.left_edge();
        let cursor = &mut self.screen_mut().cursor;

        cursor.at.column = left;
        cursor.wraps_next = false;
    }

    fn go_up(&mut self, count: u16) {
        let top = if self.cursor().row >= self.margins.top {
            self.margins.top
        } else {
            0
        };
        let cursor = &mut self.screen_mut().cursor;

        cursor.at.row = cursor.at.row.saturating_sub(count).max(top);
        cursor.wraps_next = false;
    }

    fn go_down(&mut self, count: u16) {
        let bottom = if self.cursor().row <= self.margins.bottom {
            self.margins.bottom
        } else {
            self.settings.size.rows.get() - 1
        };
        let cursor = &mut self.screen_mut().cursor;

        cursor.at.row = cursor.at.row.saturating_add(count).min(bottom);
        cursor.wraps_next = false;
    }

    fn go_forward(&mut self, count: u16) {
        let right = self.right_edge();
        let cursor = &mut self.screen_mut().cursor;

        cursor.at.column = cursor.at.column.saturating_add(count).min(right);
        cursor.wraps_next = false;
    }

    fn go_back(&mut self, count: u16) {
        if (self.modes.wraps_back || self.modes.wraps_back_over_any_row) && self.modes.wraps {
            self.go_back_over_rows(count);
            return;
        }

        let left = self.left_edge();
        let cursor = &mut self.screen_mut().cursor;

        cursor.at.column = cursor.at.column.saturating_sub(count).max(left);
        cursor.wraps_next = false;
    }

    fn go_back_over_rows(&mut self, count: u16) {
        let left = self.left_edge();
        let is_over_any = self.modes.wraps_back_over_any_row;
        let Margins {
            top, bottom, right, ..
        } = self.margins;
        let Screen { cursor, grid, .. } = self.screen_mut();
        let mut left_to_go = count;

        if mem::take(&mut cursor.wraps_next) {
            left_to_go -= 1;
        }

        while left_to_go > 0 {
            let within = cursor.at.column - left;

            if within >= left_to_go {
                cursor.at.column -= left_to_go;
                return;
            }

            let above = if cursor.at.row == top {
                bottom
            } else {
                cursor.at.row.saturating_sub(1)
            };

            if !is_over_any && (cursor.at.row == top || !grid.whole_row(above).goes_on) {
                cursor.at.column = left;
                return;
            }

            left_to_go -= within + 1;
            cursor.at = Position {
                row: above,
                column: right,
            };
        }
    }

    fn go_to(&mut self, row: u16, column: u16) {
        let last_row = self.settings.size.rows.get() - 1;
        let last_column = self.settings.size.columns.get() - 1;
        let Margins {
            top,
            bottom,
            left,
            right,
        } = self.margins;

        let at = if self.modes.origin {
            Position {
                row: row.saturating_add(top).min(bottom),
                column: column.saturating_add(left).min(right),
            }
        } else {
            Position {
                row: row.min(last_row),
                column: column.min(last_column),
            }
        };
        let cursor = &mut self.screen_mut().cursor;

        cursor.at = at;
        cursor.wraps_next = false;
    }

    fn go_to_row(&mut self, row: u16) {
        let column = self.told_position().column;

        self.go_to(row, column);
    }

    fn go_to_column(&mut self, column: u16) {
        let row = self.told_position().row;

        self.go_to(row, column);
    }

    fn told_position(&self) -> Position {
        let at = self.cursor();

        if self.modes.origin {
            Position {
                row: at.row.saturating_sub(self.margins.top),
                column: at.column.saturating_sub(self.margins.left),
            }
        } else {
            at
        }
    }

    fn go_to_tab_stop(&mut self, count: u16) {
        let right = self.right_edge();

        for _ in 0..count {
            let column = self.cursor().column;

            if column >= right {
                break;
            }

            let next = (column + 1..right).find(|column| self.tab_stops[usize::from(*column)]);

            self.screen_mut().cursor.at.column = next.unwrap_or(right);
        }
    }

    fn go_back_to_tab_stop(&mut self, count: u16) {
        for _ in 0..count {
            let column = self.cursor().column;

            if column == 0 {
                break;
            }

            let before = (0..column)
                .rev()
                .find(|column| self.tab_stops[usize::from(*column)]);

            self.screen_mut().cursor.at.column = before.unwrap_or(0);
        }

        self.screen_mut().cursor.wraps_next = false;
    }

    fn clear_tab_stops(&mut self, which: u16) {
        match which {
            0 => {
                let column = usize::from(self.cursor().column);

                self.tab_stops[column] = false;
            }

            3 => self.tab_stops.fill(false),
            _ => {}
        }
    }

    fn insert_blanks(&mut self, count: u16) {
        let at = self.cursor();

        if !(self.margins.left..=self.margins.right).contains(&at.column) {
            return;
        }

        let blank = self.blank();
        let end = self.margins.right + 1;
        let screen = self.screen_mut();

        screen
            .grid
            .row_mut(at.row)
            .insert(at.column, count, end, blank);
        screen.cursor.wraps_next = false;
    }

    fn delete_letters(&mut self, count: u16) {
        let at = self.cursor();

        if !(self.margins.left..=self.margins.right).contains(&at.column) {
            return;
        }

        let blank = self.blank();
        let end = self.margins.right + 1;
        let screen = self.screen_mut();

        screen
            .grid
            .row_mut(at.row)
            .delete(at.column, count, end, blank);
        screen.cursor.wraps_next = false;
    }

    fn erase_letters(&mut self, count: u16) {
        let at = self.cursor();
        let blank = self.blank();
        let end = at
            .column
            .saturating_add(count)
            .min(self.settings.size.columns.get());
        let screen = self.screen_mut();

        screen.grid.row_mut(at.row).fill(at.column..end, blank);
        screen.cursor.wraps_next = false;
    }

    fn insert_lines(&mut self, count: u16) {
        let at = self.cursor();

        if self.margins.holds(at) {
            self.scroll_down(at.row, count);
            self.return_carriage();
        }
    }

    fn delete_lines(&mut self, count: u16) {
        let at = self.cursor();

        if self.margins.holds(at) {
            self.scroll_up(at.row, count);
            self.return_carriage();
        }
    }

    fn insert_columns(&mut self, count: u16) {
        let column = self.cursor().column;

        if self.margins.holds(self.cursor()) {
            self.shift_columns(|row, end, blank| {
                row.insert(column, count, end, blank);
            });
        }
    }

    fn delete_columns(&mut self, count: u16) {
        let column = self.cursor().column;

        if self.margins.holds(self.cursor()) {
            self.shift_columns(|row, end, blank| {
                row.delete(column, count, end, blank);
            });
        }
    }

    fn scroll_left(&mut self, count: u16) {
        let left = self.margins.left;

        self.shift_columns(|row, end, blank| row.delete(left, count, end, blank));
    }

    fn scroll_right(&mut self, count: u16) {
        let left = self.margins.left;

        self.shift_columns(|row, end, blank| row.insert(left, count, end, blank));
    }

    fn shift_columns(&mut self, shift: impl Fn(&mut Row, u16, Cell)) {
        let blank = self.blank();
        let Margins {
            top, bottom, right, ..
        } = self.margins;
        let grid = &mut self.screen_mut().grid;

        for row in top..=bottom {
            shift(grid.row_mut(row), right + 1, blank);
        }
    }

    fn go_back_a_column(&mut self) {
        let at = self.cursor();

        if at.column == self.margins.left && self.margins.holds(at) {
            self.scroll_right(1);
        } else {
            self.screen_mut().cursor.at.column = at.column.saturating_sub(1);
        }
    }

    fn go_forward_a_column(&mut self) {
        let at = self.cursor();

        if at.column == self.margins.right && self.margins.holds(at) {
            self.scroll_left(1);
        } else {
            let last = self.settings.size.columns.get() - 1;

            self.screen_mut().cursor.at.column = (at.column + 1).min(last);
        }
    }

    fn erase_row(&mut self, which: u16, erased: Erased) {
        let at = self.cursor();
        let columns = self.settings.size.columns.get();
        let blank = self.blank();

        let range = match which {
            0 => at.column..columns,
            1 => 0..at.column + 1,
            2 => 0..columns,
            _ => return,
        };
        let is_to_the_end = range.end == columns;
        let screen = self.screen_mut();
        let row = screen.grid.row_mut(at.row);

        match erased {
            Erased::Any => row.fill(range, blank),
            Erased::Unprotected => row.fill_unprotected(range, blank),
        }

        if is_to_the_end {
            row.goes_on = false;
        }

        screen.cursor.wraps_next = false;
    }

    fn erase_screen(&mut self, which: u16, erased: Erased) {
        let at = self.cursor();
        let size = self.settings.size;

        let rows = match which {
            0 => at.row + 1..size.rows.get(),
            1 => 0..at.row,
            2 => 0..size.rows.get(),

            3 => {
                self.clear_history();
                return;
            }

            _ => return,
        };

        if which < LEAVES_NOTHING {
            self.erase_row(which, erased);
        } else {
            self.drop_placements_on_screen();
        }

        let blank = self.blank();
        let columns = 0..size.columns.get();
        let grid = &mut self.screen_mut().grid;

        for row in rows {
            let row = grid.row_mut(row);

            match erased {
                Erased::Any => row.clear(blank),
                Erased::Unprotected => row.fill_unprotected(columns.clone(), blank),
            }
        }

        self.screen_mut().cursor.wraps_next = false;
    }

    fn fill_with_letters(&mut self) {
        let size = self.settings.size;
        let letters = vec![b'E'; usize::from(size.columns.get())];

        self.margins = Margins::whole(size);
        self.go_to(0, 0);

        for row in 0..size.rows.get() {
            self.screen_mut()
                .grid
                .row_mut(row)
                .write_plain(0, &letters, &Pen::default());
        }
    }

    fn repeat_the_last(&mut self, count: u16) {
        let Some(letter) = self.last_letter else {
            return;
        };

        let most = u16::try_from(self.settings.size.cells()).unwrap_or(u16::MAX);

        self.write(&letter.to_string().repeat(usize::from(count.min(most))));
    }

    fn save_cursor(&mut self) {
        let by_origin = self.modes.origin;
        let screen = self.screen_mut();

        screen.saved = Cursor {
            by_origin,
            ..screen.cursor.clone()
        };
    }

    fn restore_cursor(&mut self) {
        let screen = self.screen_mut();

        screen.cursor = screen.saved.clone();
        self.modes.origin = self.screen().cursor.by_origin;
    }

    fn set_margins(&mut self, top: u16, bottom: u16) {
        let rows = self.settings.size.rows.get();
        let top = top.max(1) - 1;
        let bottom = if bottom == 0 { rows } else { bottom.min(rows) };

        if top + 1 >= bottom {
            return;
        }

        self.margins.top = top;
        self.margins.bottom = bottom - 1;
        self.go_to(0, 0);
    }

    fn set_side_margins(&mut self, left: u16, right: u16) {
        let columns = self.settings.size.columns.get();
        let left = left.max(1) - 1;
        let right = if right == 0 {
            columns
        } else {
            right.min(columns)
        };

        if left + 1 >= right {
            return;
        }

        self.margins.left = left;
        self.margins.right = right - 1;
        self.go_to(0, 0);
    }

    fn set_modes(&mut self, sequence: &Sequence) {
        let on = sequence.last == b'h';

        for mode in sequence.parameters.groups().filter_map(|group| group[0]) {
            match mode {
                4 => self.modes.inserts = on,
                20 => self.modes.line_feed_returns = on,
                _ => {}
            }
        }
    }

    fn set_private_modes(&mut self, sequence: &Sequence) {
        let on = sequence.last == b'h';

        for mode in sequence.parameters.groups().filter_map(|group| group[0]) {
            self.set_private_mode(mode, on);
        }
    }

    fn set_private_mode(&mut self, mode: u16, on: bool) {
        self.modes.set(mode, on);

        match mode {
            5 => self.is_all_changed = true,
            6 => self.go_to(0, 0),

            69 => {
                self.margins.left = 0;
                self.margins.right = self.settings.size.columns.get() - 1;
            }

            47 | 1047 => self.switch_screen(on, mode == 1047 && !on),

            1048 if on => self.save_cursor(),
            1048 => self.restore_cursor(),

            1049 if on => {
                self.save_cursor();
                self.switch_screen(true, false);
                self.erase_screen(LEAVES_NOTHING, Erased::Any);
            }

            1049 => {
                self.switch_screen(false, false);
                self.restore_cursor();
            }

            2026 => {
                self.synchronized_ended |= !on && self.synchronized_since.is_some();
                self.synchronized_since =
                    on.then(|| self.synchronized_since.unwrap_or_else(Instant::now));
            }

            2048 if on => self.tell_size(),
            _ => {}
        }
    }

    fn switch_screen(&mut self, to_alternate: bool, clears: bool) {
        if to_alternate == self.is_alternate {
            return;
        }

        if clears {
            self.erase_screen(LEAVES_NOTHING, Erased::Any);
        }

        let cursor = self.screen().cursor.clone();

        self.is_alternate = to_alternate;
        self.screen_mut().cursor = cursor;
        self.offset = 0;
        self.settle();
        self.selection = None;
        self.marker = None;
        self.matches.clear();
        self.lines_era = self.lines_era.wrapping_add(1);
        self.is_all_changed = true;
    }

    fn save_modes(&mut self, sequence: &Sequence) {
        for mode in sequence.parameters.groups().filter_map(|group| group[0]) {
            if let Some(on) = self.private_mode(mode) {
                self.saved_modes.insert(mode, on);
            }
        }
    }

    fn restore_modes(&mut self, sequence: &Sequence) {
        for mode in sequence.parameters.groups().filter_map(|group| group[0]) {
            if let Some(on) = self.saved_modes.get(&mode).copied() {
                self.set_private_mode(mode, on);
            }
        }
    }

    fn private_mode(&self, mode: u16) -> Option<bool> {
        match mode {
            47 | 1047 | 1049 => Some(self.is_alternate),
            mode => self.modes.is_on(mode),
        }
    }

    fn tell_mode(&mut self, mode: u16) {
        let on = match mode {
            4 => Some(self.modes.inserts),
            20 => Some(self.modes.line_feed_returns),
            _ => None,
        };

        let told = match mode {
            1 | 5 | 7 | 10 | 11 | 13..=19 => NEVER_ON,
            _ => told_mode(on),
        };

        self.reply(&format!("\x1b[{mode};{told}$y"));
    }

    fn tell_private_mode(&mut self, mode: u16) {
        let on = self.private_mode(mode);

        self.reply(&format!("\x1b[?{mode};{}$y", told_mode(on)));
    }

    fn tell_status(&mut self, asked: u16) {
        match asked {
            5 => self.reply("\x1b[0n"),

            6 => {
                let Position { row, column } = self.told_position();

                self.reply(&format!("\x1b[{};{}R", row + 1, column + 1));
            }

            _ => {}
        }
    }

    fn tell_private_status(&mut self, asked: u16) {
        match asked {
            6 => {
                let Position { row, column } = self.told_position();

                self.reply(&format!("\x1b[?{};{}R", row + 1, column + 1));
            }

            996 => self.tell_appearance(),
            _ => {}
        }
    }

    pub(super) fn tell_appearance(&mut self) {
        let appearance = if self.theme.is_dark() { 1 } else { 2 };

        self.reply(&format!("\x1b[?997;{appearance}n"));
    }

    pub(super) fn tell_size(&mut self) {
        let size = self.settings.size;
        let pixels = size.in_pixels(self.settings.cell);

        self.reply(&format!(
            "\x1b[48;{};{};{};{}t",
            size.rows, size.columns, pixels.height, pixels.width
        ));
    }

    fn do_window(&mut self, sequence: &Sequence) {
        let size = self.settings.size;
        let cell = self.settings.cell;

        let pixels = size.in_pixels(cell);

        match sequence.parameters.or(0, 0) {
            14 => self.reply(&format!("\x1b[4;{};{}t", pixels.height, pixels.width)),
            16 => self.reply(&format!("\x1b[6;{};{}t", cell.height, cell.width)),
            18 => self.reply(&format!("\x1b[8;{};{}t", size.rows, size.columns)),

            22 => {
                if self.titles.len() == MOST_TITLES {
                    self.titles.remove(0);
                }

                self.titles.push(self.title.clone());
            }

            23 => {
                if let Some(title) = self.titles.pop() {
                    self.title.clone_from(&title);
                    self.tell(Event::Titled(title));
                }
            }

            _ => {}
        }
    }

    fn set_other_keys(&mut self, sequence: &Sequence) {
        let said = &sequence.parameters;

        if said.is_empty() || said.or(0, 0) == 4 {
            self.other_keys = said.or(1, 0).min(2) as u8;
        }
    }

    fn tell_other_keys(&mut self, asked: u16) {
        if asked == 4 {
            let other_keys = self.other_keys;

            self.reply(&format!("\x1b[>4;{other_keys}m"));
        }
    }

    fn shape_cursor(&mut self, asked: u16) {
        let (shape, blinks) = match asked {
            0 => (self.settings.cursor, self.settings.cursor_blinks),
            1 | 2 => (CursorShape::Block, asked == 1),
            3 | 4 => (CursorShape::Underline, asked == 3),
            5 | 6 => (CursorShape::Beam, asked == 5),
            _ => return,
        };

        self.cursor_shape = shape;
        self.modes.cursor_blinks = blinks;
    }

    fn protect(&mut self, on: bool) {
        let pen = &mut self.screen_mut().cursor.pen;

        pen.attributes = pen.attributes.without(Attributes::PROTECTED);

        if on {
            pen.attributes |= Attributes::PROTECTED;
        }
    }

    fn reset_softly(&mut self) {
        let size = self.settings.size;

        self.modes = Modes {
            cursor_blinks: self.settings.cursor_blinks,
            mouse: self.modes.mouse,
            mouse_encoding: self.modes.mouse_encoding,
            ..Modes::default()
        };
        self.margins = Margins::whole(size);
        self.cursor_shape = self.settings.cursor;
        self.other_keys = 0;
        self.synchronized_since = None;

        let screen = self.screen_mut();
        let at = screen.cursor.at;

        screen.keyboard.clear();
        screen.saved = Cursor::default();
        screen.cursor = Cursor {
            at,
            ..Cursor::default()
        };
    }

    pub fn forget_the_scrollback(&mut self) {
        self.clear_history();
    }

    pub(super) fn clear_history(&mut self) {
        self.history.clear();
        self.offset = 0;
        self.settle();
        self.selection = None;
        self.matches.clear();
        self.lines_era = self.lines_era.wrapping_add(1);
        self.is_all_changed = true;
        self.forget_what_left_the_history();
    }

    fn set_pen(&mut self, sequence: &Sequence) {
        let pen = &mut self.screen_mut().cursor.pen;

        if sequence.parameters.is_empty() {
            *pen = Pen {
                link: pen.link.take(),
                ..Pen::default()
            };

            return;
        }

        let mut groups = sequence.parameters.groups();

        while let Some(group) = groups.next() {
            let code = group[0].unwrap_or(0);

            match code {
                0 => {
                    *pen = Pen {
                        attributes: if pen.attributes.has(Attributes::PROTECTED) {
                            Attributes::PROTECTED
                        } else {
                            Attributes::default()
                        },
                        link: pen.link.take(),
                        ..Pen::default()
                    };
                }

                1 => pen.attributes |= Attributes::BOLD,
                2 => pen.attributes |= Attributes::DIM,
                3 => pen.attributes |= Attributes::ITALIC,

                4 => {
                    let underline = match group.get(1).copied().flatten().unwrap_or(1) {
                        0 => Underline::None,
                        2 => Underline::Double,
                        3 => Underline::Curly,
                        4 => Underline::Dotted,
                        5 => Underline::Dashed,
                        _ => Underline::Single,
                    };

                    pen.attributes = pen.attributes.underlined(underline);
                }

                5 | 6 => pen.attributes |= Attributes::BLINKING,
                7 => pen.attributes |= Attributes::INVERSE,
                8 => pen.attributes |= Attributes::HIDDEN,
                9 => pen.attributes |= Attributes::STRUCK,
                21 => pen.attributes = pen.attributes.underlined(Underline::Double),

                22 => {
                    pen.attributes = pen.attributes.without(Attributes::BOLD | Attributes::DIM);
                }

                23 => pen.attributes = pen.attributes.without(Attributes::ITALIC),
                24 => pen.attributes = pen.attributes.underlined(Underline::None),
                25 => pen.attributes = pen.attributes.without(Attributes::BLINKING),
                27 => pen.attributes = pen.attributes.without(Attributes::INVERSE),
                28 => pen.attributes = pen.attributes.without(Attributes::HIDDEN),
                29 => pen.attributes = pen.attributes.without(Attributes::STRUCK),
                30..=37 => pen.foreground = Colour::indexed(code as u8 - 30),
                39 => pen.foreground = Colour::DEFAULT,
                40..=47 => pen.background = Colour::indexed(code as u8 - 40),
                49 => pen.background = Colour::DEFAULT,
                53 => pen.attributes |= Attributes::OVERLINED,
                55 => pen.attributes = pen.attributes.without(Attributes::OVERLINED),
                59 => pen.underline = Colour::DEFAULT,
                90..=97 => pen.foreground = Colour::indexed(code as u8 - 90 + 8),
                100..=107 => pen.background = Colour::indexed(code as u8 - 100 + 8),

                38 | 48 | 58 => {
                    let colour = if group.len() > 1 {
                        colour_within(&group[1..])
                    } else {
                        colour_after(&mut groups)
                    };

                    let Some(colour) = colour else {
                        continue;
                    };

                    match code {
                        38 => pen.foreground = colour,
                        48 => pen.background = colour,
                        _ => pen.underline = colour,
                    }
                }

                _ => {}
            }
        }
    }

    pub(super) fn do_device_string(&mut self, sequence: &Sequence, data: &[u8]) {
        match (sequence.private, sequence.intermediates(), sequence.last) {
            (None, [b'$'], b'q') => self.tell_setting(data),
            (None, [b'+'], b'q') => self.tell_capabilities(data),
            (None, [], b'q') => self.take_a_sixel(data),
            _ => {}
        }
    }

    fn tell_setting(&mut self, asked: &[u8]) {
        let Margins {
            top,
            bottom,
            left,
            right,
        } = self.margins;

        let setting = match asked {
            b"m" => format!("{}m", self.told_pen()),
            b"r" => format!("{};{}r", top + 1, bottom + 1),
            b"s" => format!("{};{}s", left + 1, right + 1),
            b"\"p" => "62;1\"p".to_owned(),

            b"\"q" => {
                let pen = &self.screen().cursor.pen;

                format!("{}\"q", u8::from(pen.attributes.has(Attributes::PROTECTED)))
            }

            b" q" => {
                let steady = match self.cursor_shape {
                    CursorShape::Block => 2,
                    CursorShape::Underline => 4,
                    CursorShape::Beam => 6,
                };

                format!("{} q", steady - u8::from(self.modes.cursor_blinks))
            }

            _ => {
                self.reply("\x1bP0$r\x1b\\");
                return;
            }
        };

        self.reply(&format!("\x1bP1$r{setting}\x1b\\"));
    }

    fn told_pen(&self) -> String {
        let pen = &self.screen().cursor.pen;
        let mut told = "0".to_owned();

        for (attribute, code) in [
            (Attributes::BOLD, ";1"),
            (Attributes::DIM, ";2"),
            (Attributes::ITALIC, ";3"),
            (Attributes::BLINKING, ";5"),
            (Attributes::INVERSE, ";7"),
            (Attributes::HIDDEN, ";8"),
            (Attributes::STRUCK, ";9"),
            (Attributes::OVERLINED, ";53"),
        ] {
            if pen.attributes.has(attribute) {
                told.push_str(code);
            }
        }

        match pen.attributes.underline() {
            Underline::None => {}
            Underline::Single => told.push_str(";4"),
            underline => told.push_str(&format!(";4:{}", underline as u8)),
        }

        for (colour, code) in [
            (pen.foreground, 38),
            (pen.background, 48),
            (pen.underline, 58),
        ] {
            match colour.kind() {
                ColourKind::Default => {}
                ColourKind::Indexed(index) => told.push_str(&format!(";{code}:5:{index}")),

                ColourKind::Direct(Rgb { red, green, blue }) => {
                    told.push_str(&format!(";{code}:2::{red}:{green}:{blue}"));
                }
            }
        }

        told
    }

    fn tell_capabilities(&mut self, asked: &[u8]) {
        for name in asked.split(|byte| *byte == b';') {
            let value = unhexed(name).and_then(|name| match name.as_slice() {
                b"TN" | b"name" => Some("vibeterm"),
                b"Co" | b"colors" => Some("256"),
                b"RGB" => Some("8/8/8"),
                b"Su" | b"Tc" => Some(""),
                b"Ms" => Some("\x1b]52;%p1%s;%p2%s\x07"),
                b"Smulx" => Some("\x1b[4:%p1%dm"),

                b"Setulc" => {
                    Some("\x1b[58:2::%p1%{65536}%/%d:%p1%{256}%/%{255}%&%d:%p1%{255}%&%dm")
                }

                _ => None,
            });

            let name = String::from_utf8_lossy(name).into_owned();

            match value {
                Some("") => self.reply(&format!("\x1bP1+r{name}\x1b\\")),

                Some(value) => {
                    let value = hexed(value.as_bytes());

                    self.reply(&format!("\x1bP1+r{name}={value}\x1b\\"));
                }

                None if name.bytes().all(|byte| byte.is_ascii_hexdigit()) => {
                    self.reply(&format!("\x1bP0+r{name}\x1b\\"));
                }

                None => self.reply("\x1bP0+r\x1b\\"),
            }
        }
    }

    fn tell_graphics(&mut self, sequence: &Sequence) {
        let said = &sequence.parameters;
        let item = said.or(0, 0);
        let action = said.or(1, 0);

        match (item, action) {
            (1, 1 | 4) => self.reply(&format!("\x1b[?1;0;{}S", sixel::COLOURS)),

            (2, 1 | 4) => {
                let side = sixel::LONGEST_SIDE.min(sixel::MOST_PIXELS.isqrt());

                self.reply(&format!("\x1b[?2;0;{side};{side}S"));
            }

            (1 | 2, 2 | 3) => self.reply(&format!("\x1b[?{item};3S")),
            (1 | 2, _) => self.reply(&format!("\x1b[?{item};2S")),
            _ => self.reply(&format!("\x1b[?{item};1S")),
        }
    }
}

const fn told_mode(on: Option<bool>) -> u8 {
    match on {
        None => 0,
        Some(true) => 1,
        Some(false) => 2,
    }
}

fn colour_within(said: &[Option<u16>]) -> Option<Colour> {
    let part = |value: &Option<u16>| u8::try_from(value.unwrap_or(0)).ok();

    match said {
        [Some(5), index, ..] => part(index).map(Colour::indexed),

        [Some(2), red, green, blue] | [Some(2), _, red, green, blue, ..] => Some(Colour::direct(
            Rgb::new(part(red)?, part(green)?, part(blue)?),
        )),

        _ => None,
    }
}

fn colour_after<'a>(groups: &mut impl Iterator<Item = &'a [Option<u16>]>) -> Option<Colour> {
    let mut next = || groups.next().map(|group| group[0].unwrap_or(0));

    match next()? {
        5 => u8::try_from(next()?).ok().map(Colour::indexed),

        2 => {
            let (red, green, blue) = (next()?, next()?, next()?);

            Some(Colour::direct(Rgb::new(
                u8::try_from(red).ok()?,
                u8::try_from(green).ok()?,
                u8::try_from(blue).ok()?,
            )))
        }

        _ => None,
    }
}

fn unhexed(text: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(text).ok()?;

    if !text.is_ascii() || text.len() % 2 != 0 {
        return None;
    }

    (0..text.len())
        .step_by(2)
        .map(|place| u8::from_str_radix(&text[place..place + 2], 16).ok())
        .collect()
}

fn hexed(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}
