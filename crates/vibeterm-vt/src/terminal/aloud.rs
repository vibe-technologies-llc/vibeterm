use super::Terminal;
use crate::Row;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LineAloud {
    pub number: u64,
    pub letters: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caret {
    pub line: usize,
    pub letter: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScreenAloud {
    pub lines: Vec<LineAloud>,
    pub caret: Option<Caret>,
}

impl Terminal {
    pub fn aloud(&self) -> ScreenAloud {
        let size = self.settings.size;
        let on_screen = self.first_line_on_screen();
        let first = self.first_line_seen();
        let cursor = self.cursor();
        let at = usize::from(cursor.column);

        let mut lines: Vec<LineAloud> = Vec::new();
        let mut caret = None;
        let mut unpacked = Row::default();

        for number in first..first + u64::from(size.rows.get()) {
            let is_kept = number < on_screen;

            let row = if is_kept {
                if let Some(packed) = self.history.row(number) {
                    packed.unpack_into(&mut unpacked, usize::from(size.columns.get()));
                }

                &unpacked
            } else {
                self.grid().whole_row((number - on_screen) as u16)
            };
            let has_the_cursor = !is_kept && number - on_screen == u64::from(cursor.row);

            let used = if has_the_cursor {
                row.used().max(at)
            } else {
                row.used()
            };

            if has_the_cursor {
                caret = Some(Caret {
                    line: lines.len(),
                    letter: letters_in(row, at).count(),
                });
            }

            lines.push(LineAloud {
                number,
                letters: letters_in(row, used).collect(),
            });
        }

        let told = lines
            .iter()
            .rposition(|line| !line.letters.is_empty())
            .map_or(0, |last| last + 1)
            .max(caret.map_or(0, |caret| caret.line + 1))
            .max(1);

        lines.truncate(told);
        ScreenAloud { lines, caret }
    }
}

fn letters_in(row: &Row, until: usize) -> impl Iterator<Item = String> {
    (0..until as u16)
        .map(|column| row.text_in(column..column + 1))
        .filter(|letter| !letter.is_empty())
}
