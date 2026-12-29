use std::{collections::VecDeque, mem};

use vibeterm_core::GridSize;

use crate::{
    More, Row,
    cell::{Cell, Span},
    history::{History, Packed},
    row::Marks,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mark {
    pub line: u64,
    pub column: u16,
}

enum Either<'a> {
    Packed(Packed<'a>),
    Loose(Row),
}

impl Either<'_> {
    fn goes_on(&self) -> bool {
        match self {
            Self::Packed(row) => row.goes_on(),
            Self::Loose(row) => row.goes_on,
        }
    }

    fn used(&self) -> usize {
        match self {
            Self::Packed(row) => row.used(),
            Self::Loose(row) => row.used(),
        }
    }

    fn loose(self) -> Row {
        match self {
            Self::Packed(row) => {
                let used = row.used();

                row.unpacked(used)
            }

            Self::Loose(row) => row,
        }
    }
}

#[derive(Default)]
struct Joined {
    cells: Vec<(Cell, Option<More>)>,
    marks: Vec<(usize, usize)>,
    steps: Marks,
}

pub fn wrapped_again(
    history: &mut History,
    screen: VecDeque<Row>,
    size: GridSize,
    marks: &mut [Mark],
) -> VecDeque<Row> {
    let columns = usize::from(size.columns.get());
    let first_line = history.first_line();
    let kept = history.take_all();

    let old: Vec<Either<'_>> = (first_line..kept.end())
        .filter_map(|line| kept.row(line).map(Either::Packed))
        .chain(screen.into_iter().map(Either::Loose))
        .collect();

    let mut marks_by_line: Vec<usize> = (0..marks.len()).collect();

    marks_by_line.sort_by_key(|mark| marks[*mark].line);

    let last_marked = marks.iter().map(|mark| mark.line).max().unwrap_or(0);
    let last_used = old
        .iter()
        .rposition(|row| row.used() > 0)
        .map_or(first_line, |place| first_line + place as u64);

    let end = last_marked.max(last_used);

    let mut new: VecDeque<Either<'_>> = VecDeque::with_capacity(old.len());
    let mut joined = Joined::default();
    let mut waiting = marks_by_line.into_iter().peekable();
    let mut is_joining = false;

    for (line, row) in (first_line..=end).zip(old) {
        let goes_on = row.goes_on() && line < end;
        let is_marked = waiting.peek().is_some_and(|mark| marks[*mark].line <= line);

        if !goes_on && !is_joining && !is_marked && row.used() <= columns {
            new.push_back(row);
            continue;
        }

        let start = joined.cells.len();

        while let Some(mark) = waiting.next_if(|mark| marks[*mark].line <= line) {
            joined
                .marks
                .push((mark, start + usize::from(marks[mark].column)));
        }

        joined.take(row.loose(), goes_on);
        is_joining = goes_on;

        if !goes_on {
            mem::take(&mut joined).split(columns, first_line, &mut new, marks);
        }
    }

    let rows = usize::from(size.rows.get());
    let place_of = |line: u64| line.saturating_sub(first_line) as usize;
    let cursor = marks.first().map_or(0, |mark| place_of(mark.line));

    let top = new
        .len()
        .saturating_sub(rows)
        .min(cursor)
        .max((cursor + 1).saturating_sub(rows));

    let mut screen: VecDeque<Row> = new
        .split_off(top.min(new.len()))
        .into_iter()
        .take(rows)
        .map(|row| {
            let mut row = row.loose();

            row.resize(columns);
            row
        })
        .collect();

    for row in new {
        match row {
            Either::Packed(row) => history.push_packed(&row),
            Either::Loose(mut row) => history.push(&mut row),
        }
    }

    screen.resize_with(rows, || Row::blank(columns));
    screen
}

impl Joined {
    fn take(&mut self, mut row: Row, goes_on: bool) {
        self.steps.add(row.marks);

        let used = if goes_on {
            row.cells().len()
        } else {
            row.used()
        };
        let mut more = mem::take(&mut row.more);

        for (column, cell) in (0..).zip(row.cells().iter().take(used)) {
            if cell.span != Span::LeftForTheNextRow {
                self.cells.push((*cell, more.remove(&column)));
            }
        }
    }

    fn split(
        self,
        columns: usize,
        first_line: u64,
        into: &mut VecDeque<Either<'_>>,
        marks: &mut [Mark],
    ) {
        let first_row = into.len();
        let mut row = Row::blank(columns);

        row.marks = self.steps;

        let mut column = 0;
        let mut rows = 0;
        let mut row_starts = vec![0];

        for (place, (cell, more)) in self.cells.into_iter().enumerate() {
            if columns == 1 && cell.span == Span::SecondHalf {
                continue;
            }

            let takes = if cell.span == Span::Two { 2 } else { 1 };

            if column + takes > columns && column > 0 {
                if column < columns {
                    row.leave_for_the_next_row(column as u16);
                }

                row.goes_on = true;
                into.push_back(Either::Loose(mem::replace(&mut row, Row::blank(columns))));
                row_starts.push(place);
                rows += 1;
                column = 0;
            }

            row.put(
                column,
                if takes > columns {
                    Cell::blank_on(cell.background)
                } else {
                    cell
                },
            );

            if let Some(more) = more {
                row.more.insert(column as u16, more);
            }

            column += 1;
        }

        into.push_back(Either::Loose(row));

        for (mark, place) in self.marks {
            let row = row_starts
                .partition_point(|start| *start <= place)
                .saturating_sub(1)
                .min(rows);
            let column = (place - row_starts[row]).min(columns);

            marks[mark] = Mark {
                line: first_line + (first_row + row) as u64,
                column: column as u16,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, num::NonZeroU16};

    use vibeterm_core::GridSize;

    use super::{Mark, wrapped_again};
    use crate::{Pen, Row, history::History};

    fn sized(columns: u16, rows: u16) -> GridSize {
        GridSize {
            columns: NonZeroU16::new(columns).unwrap(),
            rows: NonZeroU16::new(rows).unwrap(),
        }
    }

    fn rows(columns: usize, lines: &[&str]) -> VecDeque<Row> {
        lines
            .iter()
            .map(|line| {
                let mut row = Row::blank(columns);
                let text = line.trim_end_matches('\\');
                let mut column = 0;

                for letter in text.chars() {
                    let wide = !letter.is_ascii();

                    row.write(column, letter, wide, &Pen::default());
                    column += 1 + u16::from(wide);
                }

                row.goes_on = line.ends_with('\\');
                row
            })
            .collect()
    }

    fn said(rows: &VecDeque<Row>) -> Vec<String> {
        rows.iter()
            .map(|row| {
                let text = row.text_in(0..u16::MAX);
                let end = if row.goes_on { "\\" } else { "" };

                format!("{}{end}", text.trim_end())
            })
            .collect()
    }

    #[test]
    fn a_line_wraps_narrower_and_comes_back_whole() {
        let mut history = History::keeping(100);
        let mut marks = [Mark { line: 1, column: 2 }];
        let screen = rows(8, &["abcdefgh", "ij", "", ""]);

        let narrow = wrapped_again(&mut history, screen, sized(3, 4), &mut marks);

        assert_eq!(said(&narrow), ["abc\\", "def\\", "gh", "ij"]);
        assert_eq!(marks, [Mark { line: 3, column: 2 }]);

        let wide = wrapped_again(&mut history, narrow, sized(8, 4), &mut marks);

        assert_eq!(said(&wide), ["abcdefgh", "ij", "", ""]);
        assert_eq!(marks, [Mark { line: 1, column: 2 }]);
        assert_eq!(history.len(), 0);
    }

    #[test]
    fn what_no_longer_fits_goes_to_the_history_and_returns_from_it() {
        let mut history = History::keeping(100);
        let mut marks = [Mark { line: 3, column: 1 }];
        let screen = rows(6, &["abcdef", "ghijkl", "mn", "$"]);

        let narrow = wrapped_again(&mut history, screen, sized(3, 3), &mut marks);

        assert_eq!(said(&narrow), ["jkl", "mn", "$"]);
        assert_eq!(history.len(), 3);

        let tall = wrapped_again(&mut history, narrow, sized(6, 4), &mut marks);

        assert_eq!(said(&tall), ["abcdef", "ghijkl", "mn", "$"]);
        assert_eq!(marks, [Mark { line: 3, column: 1 }]);
        assert_eq!(history.len(), 0);
    }

    #[test]
    fn a_wide_letter_is_never_cut_in_two() {
        let mut history = History::keeping(100);
        let mut marks = [Mark { line: 0, column: 0 }];
        let screen = rows(8, &["a漢字b", "", ""]);

        let narrow = wrapped_again(&mut history, screen, sized(4, 3), &mut marks);

        assert_eq!(said(&narrow), ["a漢\\", "字b", ""]);

        let wide = wrapped_again(&mut history, narrow, sized(8, 3), &mut marks);

        assert_eq!(said(&wide), ["a漢字b", "", ""]);

        let least = wrapped_again(&mut history, wide, sized(1, 3), &mut marks);

        assert_eq!(least.len(), 3);
    }

    #[test]
    fn blank_lines_below_the_cursor_do_not_push_text_away() {
        let mut history = History::keeping(100);
        let mut marks = [Mark { line: 1, column: 0 }];
        let screen = rows(8, &["top", "$", "", "", "", ""]);

        let short = wrapped_again(&mut history, screen, sized(8, 3), &mut marks);

        assert_eq!(said(&short), ["top", "$", ""]);
        assert_eq!(history.len(), 0);
    }
}
