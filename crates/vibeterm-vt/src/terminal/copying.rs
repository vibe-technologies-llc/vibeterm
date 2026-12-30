use super::{Terminal, viewing::Line};
use crate::Row;

const CELLS_IN_A_PIECE: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhatToCopy {
    Scrollback,
    LastOutput,
    OutputAt(u64),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub text: String,
    pub restarted: bool,
    pub is_more: bool,
}

#[derive(Clone, Debug)]
pub struct Copying {
    what: WhatToCopy,
    era: Option<u64>,
    next_line: u64,
    end: u64,
    target: Option<u64>,
    carry: String,
    pending_blanks: usize,
    has_written: bool,
    logical_line: u32,
    written_lines: u32,
    top_line: Option<u32>,
    is_missing: bool,
}

impl Copying {
    pub fn new(what: WhatToCopy) -> Self {
        Self {
            what,
            era: None,
            next_line: 0,
            end: 0,
            target: None,
            carry: String::new(),
            pending_blanks: 0,
            has_written: false,
            logical_line: 1,
            written_lines: 0,
            top_line: None,
            is_missing: false,
        }
    }

    pub fn top_line(&self) -> Option<u32> {
        if self.written_lines == 0 {
            return None;
        }

        self.top_line.map(|line| line.clamp(1, self.written_lines))
    }

    pub fn is_missing(&self) -> bool {
        self.is_missing
    }

    fn reset(&mut self, era: u64) {
        self.era = Some(era);
        self.carry.clear();
        self.pending_blanks = 0;
        self.has_written = false;
        self.logical_line = 1;
        self.written_lines = 0;
        self.top_line = None;
        self.is_missing = false;
    }

    fn flush_line(&mut self, out: &mut String) {
        let trimmed = self.carry.trim_end();

        if trimmed.is_empty() {
            self.pending_blanks += 1;
        } else {
            if self.has_written {
                for _ in 0..=self.pending_blanks {
                    out.push('\n');
                }
            } else {
                for _ in 0..self.pending_blanks {
                    out.push('\n');
                }

                self.has_written = true;
            }

            out.push_str(trimmed);
            self.pending_blanks = 0;
            self.written_lines = self.logical_line;
        }

        self.carry.clear();
        self.logical_line = self.logical_line.saturating_add(1);
    }
}

impl Terminal {
    pub fn copy_a_piece(&self, copying: &mut Copying) -> Piece {
        self.copy_up_to(copying, CELLS_IN_A_PIECE)
    }

    pub fn copy_up_to(&self, copying: &mut Copying, cells: usize) -> Piece {
        let cells = cells.max(1);
        let first = if self.is_alternate {
            0
        } else {
            self.history.first_line()
        };
        let mut restarted = false;

        if copying.era != Some(self.lines_era) {
            restarted = copying.era.is_some();
            copying.reset(self.lines_era);

            let output = match copying.what {
                WhatToCopy::OutputAt(line) => self.output_at(line),
                _ => self.last_output(),
            };

            match copying.what {
                WhatToCopy::Scrollback => {
                    copying.next_line = first;
                    copying.end =
                        self.first_line_on_screen() + u64::from(self.settings.size.rows.get());
                    copying.target = Some(self.first_line_seen());
                }

                WhatToCopy::LastOutput | WhatToCopy::OutputAt(_) => match output {
                    Some((from, to)) => {
                        copying.next_line = from.line;
                        copying.end = to.line + 1;
                        copying.target = Some(from.line);
                    }

                    None => {
                        copying.is_missing = true;
                        copying.next_line = 0;
                        copying.end = 0;
                        return Piece {
                            text: String::new(),
                            restarted,
                            is_more: false,
                        };
                    }
                },
            }
        } else if copying.next_line < first {
            copying.next_line = first;
            copying.carry.clear();
        }

        let columns = usize::from(self.settings.size.columns.get());
        let mut unpacked = Row::default();
        let mut text = String::new();
        let mut seen = 0;

        while copying.next_line < copying.end && seen < cells {
            let line = copying.next_line;

            copying.next_line += 1;

            if copying.top_line.is_none() && copying.target.is_some_and(|target| line >= target) {
                copying.top_line = Some(copying.logical_line);
            }

            let Some(kept) = self.line_as_kept(line, &mut unpacked) else {
                if !copying.carry.is_empty() {
                    copying.flush_line(&mut text);
                }

                continue;
            };

            seen += columns;

            match kept {
                Line::Plain { text, .. } => copying.carry.push_str(text),
                Line::Whole(row) => copying.carry.push_str(&row.text_in(0..u16::MAX)),
            }

            if !kept.goes_on() || copying.next_line >= copying.end {
                copying.flush_line(&mut text);
            }
        }

        let is_more = copying.next_line < copying.end;

        if !is_more {
            if !copying.carry.is_empty() {
                copying.flush_line(&mut text);
            }

            if copying.has_written {
                text.push('\n');
            }
        }

        Piece {
            text,
            restarted,
            is_more,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU16, NonZeroU32};

    use vibeterm_core::{CellSize, GridSize};

    use super::{Copying, WhatToCopy};
    use crate::{Colours, CursorShape, Scroll, Settings, Terminal};

    fn terminal(columns: u16, rows: u16, scrollback_lines: usize) -> Terminal {
        Terminal::new(
            Settings {
                size: GridSize {
                    columns: NonZeroU16::new(columns).unwrap(),
                    rows: NonZeroU16::new(rows).unwrap(),
                },
                cell: CellSize {
                    width: NonZeroU32::new(10).unwrap(),
                    height: NonZeroU32::new(20).unwrap(),
                },
                scrollback_lines,
                cursor: CursorShape::Block,
                cursor_blinks: false,
            },
            Colours::default(),
        )
    }

    fn feed(terminal: &mut Terminal, text: &str) {
        let mut rest = text.as_bytes();

        while !rest.is_empty() {
            let read = terminal.read(rest);

            rest = &rest[read.length..];
        }
    }

    fn copy_all(
        terminal: &Terminal,
        what: WhatToCopy,
        cells: usize,
    ) -> (String, Option<u32>, bool) {
        let mut copying = Copying::new(what);
        let mut out = String::new();

        loop {
            let piece = terminal.copy_up_to(&mut copying, cells);

            if piece.restarted {
                out.clear();
            }

            out.push_str(&piece.text);

            if !piece.is_more {
                break;
            }
        }

        (out, copying.top_line(), copying.is_missing())
    }

    #[test]
    fn copying_joins_wrapped_rows_preserves_wide_letters_and_cuts_trailing_blanks() {
        let mut terminal = terminal(8, 4, 20);

        feed(
            &mut terminal,
            "\x1b[31mabcdefghij\x1b[0m   \r\n\r\n漢a漢字  \r\n   \r\n",
        );

        let (text, top, missing) = copy_all(&terminal, WhatToCopy::Scrollback, usize::MAX);

        assert!(!missing);
        assert_eq!(text, "abcdefghij\n\n漢a漢字\n");
        assert_eq!(top, Some(3));
    }

    #[test]
    fn copying_in_pieces_of_any_size_matches_one_piece() {
        let mut terminal = terminal(6, 3, 50);

        feed(
            &mut terminal,
            "one two three\r\n\r\n漢漢漢漢\r\nplain   \r\n   \r\nlast line wrapped here\r\n\r\n",
        );
        terminal.scroll(Scroll::Up(2));

        let whole = copy_all(&terminal, WhatToCopy::Scrollback, usize::MAX);

        for cells in [1, 2, 3, 5, 6, 7, 13, 64] {
            let chunked = copy_all(&terminal, WhatToCopy::Scrollback, cells);

            assert_eq!(chunked, whole, "piece size {cells}");
        }
    }

    #[test]
    fn copying_handles_lines_evicted_or_renumbered_between_pieces() {
        let mut terminal = terminal(6, 2, 3);

        feed(&mut terminal, "l1\r\nl2\r\nl3\r\nl4\r\nl5");

        let mut copying = Copying::new(WhatToCopy::Scrollback);

        let first = terminal.copy_up_to(&mut copying, 6);

        assert!(first.is_more);
        assert!(!first.restarted);

        feed(&mut terminal, "\r\nl6\r\nl7\r\nl8");

        let mut text = first.text;

        loop {
            let piece = terminal.copy_up_to(&mut copying, 6);

            text.push_str(&piece.text);

            if !piece.is_more {
                break;
            }
        }

        assert!(text.contains("l5") && !text.contains("l2"));

        let mut resizing = Copying::new(WhatToCopy::Scrollback);

        let before = terminal.copy_up_to(&mut resizing, 6);

        assert!(before.is_more);

        terminal.resize(
            GridSize {
                columns: NonZeroU16::new(10).unwrap(),
                rows: NonZeroU16::new(2).unwrap(),
            },
            CellSize {
                width: NonZeroU32::new(10).unwrap(),
                height: NonZeroU32::new(20).unwrap(),
            },
        );

        let after = terminal.copy_up_to(&mut resizing, 6);

        assert!(after.restarted);
    }

    #[test]
    fn copying_in_the_alternate_screen_gives_only_what_it_shows() {
        let mut terminal = terminal(10, 3, 20);

        feed(&mut terminal, "main-1\r\nmain-2\r\nmain-3\r\nmain-4\r\n");
        feed(&mut terminal, "\x1b[?1049h\x1b[Halt-top\r\nalt-mid");

        let (text, top, missing) = copy_all(&terminal, WhatToCopy::Scrollback, 4);

        assert!(!missing);
        assert_eq!(text, "alt-top\nalt-mid\n");
        assert_eq!(top, Some(1));
    }

    #[test]
    fn copying_the_last_output_gives_only_that_command_and_reports_when_none_is_known() {
        let mut terminal = terminal(20, 6, 20);

        feed(&mut terminal, "plain text without marks\r\n");

        let (_, _, missing) = copy_all(&terminal, WhatToCopy::LastOutput, 8);

        assert!(missing);

        feed(
            &mut terminal,
            "\x1b]133;A\x07$ echo hi\r\n\x1b]133;C\x07first\r\nsecond\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ ",
        );

        let (text, top, missing) = copy_all(&terminal, WhatToCopy::LastOutput, 8);

        assert!(!missing);
        assert_eq!(text, "first\nsecond\n");
        assert_eq!(top, Some(1));
    }
}
