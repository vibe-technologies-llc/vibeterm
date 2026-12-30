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

    fn loose(self, columns: usize) -> Row {
        match self {
            Self::Packed(row) => row.unpacked(columns),
            Self::Loose(row) => row,
        }
    }
}

#[derive(Default)]
struct Joined {
    cells: Vec<Cell>,
    more: Vec<(usize, More)>,
    marks: Vec<(usize, usize)>,
    steps: Marks,
}

pub fn fitted(
    history: &mut History,
    screen: VecDeque<Row>,
    size: GridSize,
    marks: &mut [Mark],
) -> VecDeque<Row> {
    let columns = usize::from(size.columns.get());
    let is_as_wide = screen.iter().all(|row| row.cells().len() == columns);

    if is_as_wide {
        moved_up_or_down(history, screen, size, marks)
    } else {
        wrapped_again(history, screen, size, marks)
    }
}

fn first_line_shown(end: u64, rows: usize, cursor: u64) -> u64 {
    let rows = rows as u64;

    (end + 1)
        .saturating_sub(rows)
        .min(cursor)
        .max((cursor + 1).saturating_sub(rows))
}

fn moved_up_or_down(
    history: &mut History,
    mut screen: VecDeque<Row>,
    size: GridSize,
    marks: &[Mark],
) -> VecDeque<Row> {
    let columns = usize::from(size.columns.get());
    let rows = usize::from(size.rows.get());

    let first_line = history.first_line();
    let begins = history.end();
    let cursor = marks.first().map_or(first_line, |mark| mark.line);

    let last_marked = marks.iter().map(|mark| mark.line).max().unwrap_or(0);
    let last_used = screen
        .iter()
        .rposition(|row| row.used() > 0)
        .map_or(begins, |place| begins + place as u64);

    let end = last_marked.max(last_used);
    let top = first_line_shown(end, rows, cursor).max(first_line);

    if let Some(last) = screen.get_mut((end - begins) as usize) {
        last.goes_on = false;
    }

    if let Some(back) = begins.checked_sub(top) {
        let mut shown = history.take_last(back as usize, columns);

        shown.append(&mut screen);
        screen = shown;
    } else {
        for mut row in screen.drain(..(top - begins) as usize) {
            history.push(&mut row);
        }
    }

    screen.resize_with(rows, || Row::blank(columns));
    screen
}

fn wrapped_again(
    history: &mut History,
    screen: VecDeque<Row>,
    size: GridSize,
    marks: &mut [Mark],
) -> VecDeque<Row> {
    let columns = usize::from(size.columns.get());
    let was_columns = screen.front().map_or(columns, |row| row.cells().len());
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

    for (line, mut row) in (first_line..=end).zip(old) {
        if let Either::Loose(last) = &mut row
            && line == end
        {
            last.goes_on = false;
        }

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

        joined.take(row.loose(was_columns), goes_on);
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
            let mut row = row.loose(columns);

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
        let begins = self.cells.len();

        self.more.extend(
            mem::take(&mut row.more)
                .into_iter()
                .filter(|(column, _)| usize::from(*column) < used)
                .map(|(column, more)| (begins + usize::from(column), more)),
        );
        self.cells.extend(
            row.cells()[..used]
                .iter()
                .filter(|cell| cell.span != Span::LeftForTheNextRow),
        );
    }

    fn fit_letters_into_one_column(&mut self) {
        let before = mem::take(&mut self.cells);
        let mut places = Vec::with_capacity(before.len());

        for cell in before {
            places.push(self.cells.len());

            match cell.span {
                Span::SecondHalf => {}
                Span::Two => self.cells.push(Cell::blank_on(cell.background)),
                _ => self.cells.push(cell),
            }
        }

        let past = self.cells.len();
        let moved = |place: usize| places.get(place).copied().unwrap_or(past);

        self.more.iter_mut().for_each(|(of, _)| *of = moved(*of));
        self.marks
            .iter_mut()
            .for_each(|(_, place)| *place = moved(*place));
    }

    fn split(
        mut self,
        columns: usize,
        first_line: u64,
        into: &mut VecDeque<Either<'_>>,
        marks: &mut [Mark],
    ) {
        if columns == 1 {
            self.fit_letters_into_one_column();
        }

        let first_row = into.len();
        let mut more = self.more.into_iter().peekable();
        let mut row_starts = Vec::with_capacity(1 + self.cells.len() / columns);
        let mut place = 0;

        loop {
            let left = &self.cells[place..];
            let is_last = left.len() <= columns;

            let would_cut_a_letter = !is_last
                && left[columns].span == Span::SecondHalf
                && left[columns - 1].span == Span::Two;
            let taken = left.len().min(columns) - usize::from(would_cut_a_letter);

            let mut row = Row::blank(columns);

            row.begin_with(&left[..taken]);
            row.goes_on = !is_last;

            if would_cut_a_letter {
                row.leave_for_the_next_row(taken as u16);
            }

            if place == 0 {
                row.marks = self.steps;
            }

            while let Some((of, more)) = more.next_if(|(of, _)| *of < place + taken) {
                row.more.insert((of - place) as u16, more);
            }

            into.push_back(Either::Loose(row));
            row_starts.push(place);

            if is_last {
                break;
            }

            place += taken;
        }

        for (mark, place) in self.marks {
            let row = row_starts
                .partition_point(|start| *start <= place)
                .saturating_sub(1);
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

    use super::{Mark, fitted, moved_up_or_down, wrapped_again};
    use crate::{Pen, Row, history::History, row::Marks};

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
    #[test]
    fn a_height_changed_leaves_what_wrapping_everything_again_leaves() {
        const COLUMNS: u16 = 6;
        const TEXTS: usize = 6;
        const LINES: [&str; 8] = [
            "ab",
            "abcdef\\",
            "漢字",
            "a漢字b\\",
            "ghijkl",
            "$ ls",
            "",
            "",
        ];

        let mut seed = 0x9e37_79b9_u32;

        let mut any_below = move |most: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize % most
        };

        for _ in 0..400 {
            let most = [0, 3, 40][any_below(3)];
            let height = 1 + any_below(9);
            let lines: Vec<&str> = (0..any_below(20) + height)
                .scan(false, |goes_on, _| {
                    let line = LINES[any_below(if *goes_on { TEXTS } else { LINES.len() })];

                    *goes_on = line.ends_with('\\');
                    Some(line)
                })
                .chain(["end"])
                .collect();

            let (above, shown) = lines.split_at(lines.len() - height);

            let mut histories = [History::keeping(most), History::keeping(most)];

            for history in &mut histories {
                let mut begins_a_line = true;

                for mut row in rows(usize::from(COLUMNS), above) {
                    if begins_a_line {
                        row.marks.add(Marks::PROMPT);
                    }

                    begins_a_line = !row.goes_on;
                    history.push(&mut row);
                }
            }

            let [moved, wrapped] = &mut histories;
            let cursor = Mark {
                line: moved.end() + any_below(height) as u64,
                column: any_below(6) as u16,
            };
            let mut marks = [cursor];
            let mut screens = [(); 2].map(|()| rows(usize::from(COLUMNS), shown));

            for _ in 0..4 {
                let size = sized(COLUMNS, 1 + any_below(9) as u16);
                let [first, second] = screens;

                screens = [
                    moved_up_or_down(moved, first, size, &marks),
                    wrapped_again(wrapped, second, size, &mut marks),
                ];

                assert_eq!(said(&screens[0]), said(&screens[1]));
                assert_eq!(marks, [cursor]);
                assert_eq!(moved.first_line(), wrapped.first_line());
                assert_eq!(moved.end(), wrapped.end());

                for line in moved.first_line()..moved.end() {
                    let [one, other] = [&*moved, &*wrapped]
                        .map(|history| history.row(line).unwrap().unpacked(usize::from(COLUMNS)));

                    assert_eq!(one, other);
                    assert_eq!(one.goes_on, other.goes_on);
                    assert_eq!(one.marks, other.marks);
                }
            }
        }
    }

    #[test]
    fn a_failed_command_brought_back_on_screen_is_no_longer_kept_as_one_of_the_history() {
        let mut history = History::keeping(100);
        let mut marks = [Mark { line: 3, column: 0 }];
        let mut above = rows(6, &["one", "two", "three"]);

        above[1].marks.add(Marks::FAILED);
        above.iter_mut().for_each(|row| history.push(row));

        assert_eq!(history.failed().collect::<Vec<_>>(), [1]);

        let shown = fitted(&mut history, rows(6, &["$"]), sized(6, 3), &mut marks);

        assert_eq!(said(&shown), ["two", "three", "$"]);
        assert!(shown[0].marks.has(Marks::FAILED));
        assert_eq!(history.failed().count(), 0);
        assert_eq!(history.len(), 1);
    }
}
