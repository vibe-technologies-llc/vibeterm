use super::Terminal;
use crate::{Attributes, Colour, Pen, Row, View, width::width_of};

const ROOM_FOR_A_SIGN: usize = 3;
const FEWEST_LETTERS_SHOWN: usize = 4;
const A_LETTER: &str = "•";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hidden<'a> {
    pub line: u64,
    pub asked: &'a str,
    pub letters: usize,
    pub warning: Option<&'a str>,
}

impl Terminal {
    pub fn look_at_a_prompt(&self, view: &mut View, hidden: &Hidden<'_>) {
        let Some(place) = hidden
            .line
            .checked_sub(view.first_line)
            .and_then(|place| usize::try_from(place).ok())
            .filter(|place| *place < view.rows.len())
        else {
            return;
        };
        let Some(asked) = self.row_of(hidden.line) else {
            return;
        };

        let goes_on_for = (hidden.line..)
            .map_while(|line| self.row_of(line))
            .take_while(|row| row.goes_on)
            .count();
        let end = (place + goes_on_for + 1).min(view.rows.len());

        let letters = match said_back_on(&asked) {
            0 => hidden.letters,
            _ if goes_on_for > 0 => hidden.letters,
            told => told,
        };
        let (row, column) = written(usize::from(view.size.columns.get()), hidden, letters);

        for seen in &mut view.rows[place..end] {
            seen.row = Row::blank(row.cells().len());
            seen.held.clear();
            seen.has_changed = true;
        }

        view.rows[place].row = row;
        view.stands_in = place..end;

        if let Some(cursor) = &mut view.cursor {
            cursor.at.row = place as u16;
            cursor.at.column = column as u16;
            cursor.is_wide = false;
        }
    }
}

fn said_back_on(row: &Row) -> usize {
    row.text_in(0..u16::MAX)
        .trim_end()
        .chars()
        .rev()
        .take_while(|letter| *letter == '*')
        .count()
}

fn written(columns: usize, hidden: &Hidden<'_>, letters: usize) -> (Row, usize) {
    const BETWEEN: usize = 2;
    const WARNS: Pen = Pen {
        foreground: Colour::Indexed(3),
        background: Colour::Default,
        attributes: Attributes::BOLD,
        underline: Colour::Default,
        link: None,
    };

    let mut row = Row::blank(columns);
    let plain = Pen::default();
    let last = columns - 1;

    let named = write(
        &mut row,
        ROOM_FOR_A_SIGN.min(last),
        hidden.asked,
        &plain,
        last.saturating_sub(FEWEST_LETTERS_SHOWN + 1),
    );
    let start = (named + 1).min(last);

    let warning = hidden.warning.filter(|warning| {
        start + FEWEST_LETTERS_SHOWN + 1 + BETWEEN + warning.chars().count() <= columns
    });
    let kept = warning.map_or(0, |warning| BETWEEN + warning.chars().count());
    let shown = letters.min(last.saturating_sub(start + kept));

    let cursor = write(&mut row, start, &A_LETTER.repeat(shown), &plain, last);

    if let Some(warning) = warning {
        write(&mut row, cursor + BETWEEN, warning, &WARNS, columns);
    }

    (row, cursor)
}

fn write(row: &mut Row, from: usize, text: &str, pen: &Pen, end: usize) -> usize {
    let mut column = from;

    for letter in text.chars() {
        let Some(width @ 1..=2) = width_of(letter) else {
            continue;
        };

        if column + width > end {
            break;
        }

        row.write(column as u16, letter, width == 2, pen);
        column += width;
    }

    column
}
