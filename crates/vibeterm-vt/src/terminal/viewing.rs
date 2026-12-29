use std::{cmp::Ordering, mem, ops::Range, time::Instant};

use vibeterm_core::{Position, Rgb};
use vibeterm_image::{PLACEHOLDER, Place, id_in};

use super::Terminal;
use crate::{
    By, Colour, ColourKind, CursorSeen, CursorShape, Edge, Highlight, Match, Point, Reason, Row,
    RowSeen, Selection, Span, View, view::Held,
};

const BREAKS_WORDS: &str = " \t\"'`()[]{}<>|,;│";
const MOST_MATCHES: usize = 10_000;
const MOST_FAILED_SHOWN: usize = 256;
const MOST_ROWS_JOINED: u64 = 128;
const LONGEST_ADDRESS: usize = 4096;
const FOUND_IN_TEXT: [&str; 7] = [
    "https://", "http://", "file://", "mailto:", "ftp://", "ssh://", "git://",
];
const ENDS_NO_ADDRESS: &str = ".,:;!?'";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scroll {
    Up(usize),
    Down(usize),
    PageUp,
    PageDown,
    ToTheTop,
    ToTheBottom,
    To(usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkSeen {
    pub address: String,
    pub on: Vec<(u64, Range<u16>)>,
}

pub(super) struct WholeLine {
    pub letters: Vec<(char, Edge)>,
}

impl Terminal {
    pub fn scroll(&mut self, by: Scroll) {
        self.halt(Instant::now());

        let page = usize::from(self.settings.size.rows.get()).max(2) - 1;
        let most = if self.is_alternate {
            0
        } else {
            self.history.len()
        };

        let offset = match by {
            Scroll::Up(lines) => self.offset.saturating_add(lines),
            Scroll::Down(lines) => self.offset.saturating_sub(lines),
            Scroll::PageUp => self.offset + page,
            Scroll::PageDown => self.offset.saturating_sub(page),
            Scroll::ToTheTop => most,
            Scroll::ToTheBottom => 0,
            Scroll::To(lines) => lines,
        }
        .min(most);

        self.moved += self.offset as f64 + f64::from(self.part) - offset as f64;
        self.part = 0.0;

        if offset != self.offset {
            self.offset = offset;
            self.is_all_changed = true;
        }
    }

    pub fn scroll_finely(&mut self, lines_up: f32) {
        self.halt(Instant::now());
        self.put_at(self.lines_up() + f64::from(lines_up));
    }

    pub(super) fn lines_up(&self) -> f64 {
        self.offset as f64 + f64::from(self.part)
    }

    pub(super) fn put_at(&mut self, lines_up: f64) {
        let wanted = lines_up.clamp(0.0, self.lines_kept() as f64);

        self.offset = wanted.floor() as usize;
        self.part = wanted.fract() as f32;
        self.is_settled = true;
    }

    pub fn show_the_end(&mut self) {
        self.scroll(Scroll::ToTheBottom);
        self.settle();
    }

    pub(super) fn settle(&mut self) {
        self.part = 0.0;
        self.moved = 0.0;
        self.coast = None;
        self.is_settled = true;
    }

    pub fn part_of_a_line_above(&self) -> f32 {
        self.part
    }

    pub fn is_scrolled_back(&self) -> bool {
        self.offset > 0 || self.part > 0.0
    }

    pub fn lines_kept(&self) -> usize {
        if self.is_alternate {
            0
        } else {
            self.history.len()
        }
    }

    pub fn first_line_seen(&self) -> u64 {
        self.first_line_on_screen() - self.offset as u64
    }

    pub fn look(&mut self, view: &mut View, pointed: Option<&LinkSeen>) {
        let size = self.settings.size;
        let columns = size.columns.get();
        let on_screen = self.first_line_on_screen();
        let is_another = view.is_new || view.size != size || self.seen_in != view.id;
        let (top, shift) = self.glided(view, is_another);

        let rows_above = on_screen - top;
        let rows = usize::from(size.rows.get()) + usize::from(shift > 0);

        let is_all = mem::take(&mut self.is_all_changed)
            || is_another
            || view.rows_above != rows_above
            || view.rows.len() != rows;

        view.size = size;
        view.cell = self.settings.cell;
        view.is_new = false;
        self.seen_in = view.id;
        view.is_inverse = self.modes.inverse_screen;
        view.is_alternate = self.is_alternate();
        view.shift = shift;
        view.rows_above = rows_above;
        view.first_line = top;
        view.lines_above =
            rows_above as f32 - shift as f32 / self.settings.cell.height.get() as f32;
        view.lines_kept = self.lines_kept();
        view.rows.resize_with(rows, RowSeen::default);

        if view.colours != self.colours {
            view.colours.clone_from(&self.colours);
        }

        let alternate = &mut self.alternate;
        let main = &mut self.main;

        let grid = if self.is_alternate {
            &mut alternate.grid
        } else {
            &mut main.grid
        };

        let stood_in = mem::replace(&mut view.stands_in, 0..0);

        for (place, (line, seen)) in (top..).zip(&mut view.rows).enumerate() {
            let mut has_changed = is_all || stood_in.contains(&place);

            if line < on_screen {
                if has_changed && let Some(packed) = self.history.row(line) {
                    packed.unpack_into(&mut seen.row, usize::from(columns));
                }
            } else {
                let row = (line - on_screen) as u16;

                has_changed |= grid.take_row_damage(row);

                if has_changed {
                    seen.row.clone_from(grid.whole_row(row));
                }
            }

            if has_changed {
                held_in(&seen.row, &mut seen.held);
            }

            let highlights = highlights_on(
                line,
                columns,
                self.selection.as_ref(),
                &self.matches,
                self.match_shown,
                pointed,
            );

            if highlights != seen.highlights {
                seen.highlights = highlights;
                has_changed = true;
            }

            seen.has_changed = has_changed;
        }

        self.tell_how_commands_went(view);
        view.cursor = match self.marker {
            Some(marker) => self.marker_seen(marker.at, top, rows),
            None => self.cursor_seen(rows_above, rows),
        };
        view.pictures.clear();
        self.placements_shown(top, &mut view.pictures);

        for (row, seen) in (0..).zip(&view.rows) {
            for held in &seen.held {
                let shown = self.placeholder_shown(held.place, held.count, row, held.column);

                view.pictures.extend(shown);
            }
        }

        view.pictures.sort_by_key(|shown| shown.depth);
    }

    fn tell_how_commands_went(&self, view: &mut View) {
        view.failed.clear();

        if self.is_alternate {
            return;
        }

        let whole = (view.lines_kept + usize::from(view.size.rows.get())) as f32;
        let first = self.history.first_line();

        view.failed.extend(
            self.failed_lines()
                .take(MOST_FAILED_SHOWN)
                .map(|line| (line - first) as f32 / whole),
        );
    }

    fn glided(&mut self, view: &mut View, is_another: bool) -> (u64, u32) {
        let height = f64::from(self.settings.cell.height.get());
        let moved = std::mem::take(&mut self.moved);
        let is_settled = std::mem::take(&mut self.is_settled) || is_another || self.is_alternate;

        let left_to_coast = self.left_to_coast(view.glides_at);
        let glides = match view.glides_at {
            Some(now) if !is_settled => {
                let most = f64::from(self.settings.size.rows.get());

                view.glide.moved_by(moved, most, now)
            }

            _ => {
                view.glide.settle();
                0.0
            }
        };

        let away = glides + left_to_coast;

        view.is_moving = away != 0.0;

        let first = if self.is_alternate {
            0
        } else {
            self.history.first_line()
        };
        let shown = (self.first_line_seen() as f64 - f64::from(self.part) + away)
            .clamp(first as f64, self.first_line_on_screen() as f64);
        let top = shown.floor();

        let shift = ((shown - top) * height).round();

        if shift >= height {
            (top as u64 + 1, 0)
        } else {
            (top as u64, shift as u32)
        }
    }

    fn marker_seen(&self, at: Edge, top: u64, rows: usize) -> Option<CursorSeen> {
        let row = at.line.checked_sub(top)?;
        let is_wide = self.past(at).column > at.column + 1;

        (row < rows as u64).then_some(CursorSeen {
            at: Position {
                row: row as u16,
                column: at.column,
            },
            shape: CursorShape::Block,
            is_wide,
            blinks: false,
        })
    }

    fn cursor_seen(&self, rows_above: u64, rows: usize) -> Option<CursorSeen> {
        let mut at = self.cursor();

        let row = usize::from(at.row).saturating_add(rows_above as usize);

        if !self.modes.cursor_shows || row >= rows {
            return None;
        }

        let cells = self.grid().row(at.row);

        if cells[usize::from(at.column)].span == Span::SecondHalf {
            at.column -= 1;
        }

        Some(CursorSeen {
            is_wide: cells[usize::from(at.column)].span == Span::Two,
            at: Position {
                row: row as u16,
                column: at.column,
            },
            shape: self.cursor_shape,
            blinks: self.modes.cursor_blinks,
        })
    }

    pub fn select(&mut self, by: By, at: Point) {
        let (from, to) = self.grown(by, at, at);

        self.selection = Some(Selection {
            by,
            anchor: at,
            from,
            to,
        });
    }

    pub fn select_to(&mut self, at: Point) {
        let Some(Selection { by, anchor, .. }) = self.selection else {
            return;
        };

        let (from, to) = self.grown(by, anchor, at);

        self.selection = Some(Selection {
            by,
            anchor,
            from,
            to,
        });
    }

    pub fn select_all(&mut self) {
        let size = self.settings.size;
        let first = if self.is_alternate {
            0
        } else {
            self.history.first_line()
        };
        let last = self.first_line_on_screen() + u64::from(size.rows.get()) - 1;
        let anchor = Point {
            line: first,
            column: 0,
            is_past_the_middle: false,
        };

        self.selection = Some(Selection {
            by: By::Letter,
            anchor,
            from: anchor.edge(),
            to: Edge {
                line: last,
                column: size.columns.get(),
            },
        });
    }

    pub fn select_nothing(&mut self) {
        self.selection = None;
    }

    pub fn has_selection(&self) -> bool {
        self.selection
            .is_some_and(|selection| !selection.is_empty())
    }

    pub fn selected_text(&self) -> Option<String> {
        let Selection { by, from, to, .. } =
            self.selection.filter(|selection| !selection.is_empty())?;

        self.text_between(from, to, by)
    }

    pub(super) fn select_between(&mut self, from: Edge, to: Edge, by: By) {
        self.selection = Some(Selection {
            by,
            anchor: Point {
                line: from.line,
                column: from.column,
                is_past_the_middle: false,
            },
            from,
            to,
        });
    }

    pub(super) fn text_between(&self, from: Edge, to: Edge, by: By) -> Option<String> {
        let selection = Selection {
            by,
            anchor: Point {
                line: from.line,
                column: from.column,
                is_past_the_middle: false,
            },
            from,
            to,
        };
        let columns = self.settings.size.columns.get();
        let mut text = String::new();

        for line in selection.from.line..=selection.to.line {
            let Some(row) = self.row_of(line) else {
                continue;
            };

            let range = selection.on(line, columns).unwrap_or(0..0);
            let is_joined = row.goes_on && selection.by != By::Block && range.end == columns;
            let part = row.text_in(range);

            if is_joined {
                text.push_str(&part);
            } else {
                text.push_str(part.trim_end());

                if line < selection.to.line {
                    text.push('\n');
                }
            }
        }

        Some(text)
    }

    pub(super) fn grown(&self, by: By, anchor: Point, head: Point) -> (Edge, Edge) {
        let (first, last) = if head.edge() < anchor.edge() {
            (head, anchor)
        } else {
            (anchor, head)
        };

        match by {
            By::Letter => (first.edge(), last.edge()),

            By::Block => {
                let columns = [first.edge().column, last.edge().column];

                (
                    Edge {
                        line: first.line,
                        column: columns[0].min(columns[1]),
                    },
                    Edge {
                        line: last.line,
                        column: columns[0].max(columns[1]),
                    },
                )
            }

            By::Word => (self.word_at(first).0, self.word_at(last).1),

            By::Line => {
                let mut start = first.line;
                let mut end = last.line;

                while start > 0 && self.row_of(start - 1).is_some_and(|row| row.goes_on) {
                    start -= 1;
                }

                while self.row_of(end).is_some_and(|row| row.goes_on) {
                    end += 1;
                }

                (
                    Edge {
                        line: start,
                        column: 0,
                    },
                    Edge {
                        line: end,
                        column: self.settings.size.columns.get(),
                    },
                )
            }
        }
    }

    fn word_at(&self, at: Point) -> (Edge, Edge) {
        let here = Edge {
            line: at.line,
            column: at.column,
        };
        let one_cell = (
            here,
            Edge {
                column: at.column + 1,
                ..here
            },
        );

        let Some(line) = self.whole_line(at.line) else {
            return one_cell;
        };

        let place = line
            .letters
            .partition_point(|(_, edge)| *edge <= here)
            .saturating_sub(1);

        let Some((letter, _)) = line.letters.get(place) else {
            return one_cell;
        };

        let kind = is_break(*letter);
        let is_same = |(letter, _): &&(char, Edge)| is_break(*letter) == kind;

        if kind && *letter != ' ' {
            return one_cell;
        }

        let start = place
            - line.letters[..place]
                .iter()
                .rev()
                .take_while(is_same)
                .count();
        let end = place + line.letters[place..].iter().take_while(is_same).count() - 1;

        (line.letters[start].1, self.past(line.letters[end].1))
    }

    pub(super) fn past(&self, edge: Edge) -> Edge {
        let is_wide = self
            .row_of(edge.line)
            .and_then(|row| row.cells().get(usize::from(edge.column)).copied())
            .is_some_and(|cell| cell.span == Span::Two);

        Edge {
            column: edge.column + 1 + u16::from(is_wide),
            ..edge
        }
    }

    pub(super) fn row_of(&self, line: u64) -> Option<Row> {
        let on_screen = self.first_line_on_screen();

        if line >= on_screen {
            let row = u16::try_from(line - on_screen).ok()?;

            return (row < self.settings.size.rows.get())
                .then(|| self.grid().whole_row(row).clone());
        }

        let columns = usize::from(self.settings.size.columns.get());

        self.history.row(line).map(|row| row.unpacked(columns))
    }

    pub(super) fn whole_line(&self, line: u64) -> Option<WholeLine> {
        let earliest = line.saturating_sub(MOST_ROWS_JOINED);
        let latest = line + MOST_ROWS_JOINED;
        let mut first = line;

        while first > earliest && self.row_of(first - 1).is_some_and(|row| row.goes_on) {
            first -= 1;
        }

        let mut letters = Vec::new();
        let mut next = first;

        loop {
            let Some(row) = self.row_of(next) else {
                return (next > first).then_some(WholeLine { letters });
            };

            for (column, cell) in (0..).zip(row.cells()) {
                if matches!(cell.span, Span::One | Span::Two) {
                    letters.push((cell.letter, Edge { line: next, column }));
                }
            }

            if !row.goes_on || next == latest {
                return Some(WholeLine { letters });
            }

            next += 1;
        }
    }

    pub fn link_at(&self, line: u64, column: u16) -> Option<LinkSeen> {
        let row = self.row_of(line)?;

        if let Some(link) = row.more(column).and_then(|more| more.link.as_ref()) {
            let first = self.first_line_seen();
            let rows = u64::from(self.settings.size.rows.get());
            let mut on = Vec::new();

            for line in first..first + rows {
                let Some(row) = self.row_of(line) else {
                    continue;
                };

                for column in 0..self.settings.size.columns.get() {
                    let is_same = row
                        .more(column)
                        .and_then(|more| more.link.as_ref())
                        .is_some_and(|other| {
                            std::sync::Arc::ptr_eq(link, other)
                                || link.id.is_some() && link == other
                        });

                    if is_same {
                        push_column(&mut on, line, column);
                    }
                }
            }

            return Some(LinkSeen {
                address: link.address.clone(),
                on,
            });
        }

        let whole = self.whole_line(line)?;
        let here = Edge { line, column };

        let place = whole.letters.iter().position(|(_, edge)| *edge == here)?;

        let range = address_around(&whole.letters, place)?;
        let mut on = Vec::new();

        for (_, edge) in &whole.letters[range.clone()] {
            push_column(&mut on, edge.line, edge.column);
        }

        Some(LinkSeen {
            address: whole.letters[range]
                .iter()
                .map(|(letter, _)| letter)
                .collect(),
            on,
        })
    }

    pub fn search(&mut self, wanted: &str) -> usize {
        self.matches.clear();
        self.match_shown = 0;

        if wanted.is_empty() {
            return 0;
        }

        let minds_case = wanted.chars().any(char::is_uppercase);
        let folded = |letter: char| {
            if minds_case {
                letter
            } else {
                letter.to_lowercase().next().unwrap_or(letter)
            }
        };
        let wanted: Vec<char> = wanted.chars().map(folded).collect();

        let end = self.first_line_on_screen() + u64::from(self.settings.size.rows.get());
        let mut line = if self.is_alternate {
            0
        } else {
            self.history.first_line()
        };
        let mut letters: Vec<(char, Edge)> = Vec::new();
        let mut matches = Vec::new();

        while line < end {
            letters.clear();

            loop {
                let Some(row) = self.row_of(line) else {
                    line += 1;
                    break;
                };

                for (column, cell) in (0..).zip(row.cells()) {
                    if matches!(cell.span, Span::One | Span::Two) {
                        letters.push((folded(cell.letter), Edge { line, column }));
                    }
                }

                line += 1;

                if !row.goes_on {
                    break;
                }
            }

            let mut place = 0;

            while place + wanted.len() <= letters.len() {
                let is_here = letters[place..]
                    .iter()
                    .zip(&wanted)
                    .all(|((letter, _), wanted)| letter == wanted);

                if !is_here {
                    place += 1;
                    continue;
                }

                matches.push(Match {
                    from: letters[place].1,
                    to: self.past(letters[place + wanted.len() - 1].1),
                });
                place += wanted.len();
            }
        }

        let over = matches.len().saturating_sub(MOST_MATCHES);

        matches.drain(..over);
        self.matches = matches;
        self.match_shown = self.matches.len().saturating_sub(1);
        self.show_the_match();
        self.matches.len()
    }

    pub fn next_match(&mut self, is_forward: bool) -> usize {
        let count = self.matches.len();

        if count > 0 {
            let step = if is_forward { 1 } else { count - 1 };

            self.match_shown = (self.match_shown + step) % count;
            self.show_the_match();
        }

        self.match_shown
    }

    pub fn has_nothing_to_show(&self) -> bool {
        self.lines_kept() == 0
            && (0..self.settings.size.rows.get()).all(|row| self.grid().whole_row(row).is_blank())
    }

    pub fn stop_searching(&mut self) {
        self.matches.clear();
        self.match_shown = 0;
    }

    fn show_the_match(&mut self) {
        let Some(shown) = self.matches.get(self.match_shown) else {
            return;
        };

        let rows = u64::from(self.settings.size.rows.get());
        let top = self.first_line_seen();
        let line = shown.from.line;

        if (top..top + rows).contains(&line) {
            return;
        }

        let wanted_top = line.saturating_sub(rows / 2);
        let offset = self.first_line_on_screen().saturating_sub(wanted_top);

        self.scroll(Scroll::To(offset as usize));
    }

    pub fn text_seen(&self) -> Vec<String> {
        let top = self.first_line_seen();

        (top..top + u64::from(self.settings.size.rows.get()))
            .filter_map(|line| self.row_of(line))
            .map(|row| row.text_in(0..u16::MAX).trim_end().to_owned())
            .collect()
    }
}

pub(super) fn is_break(letter: char) -> bool {
    BREAKS_WORDS.contains(letter)
}

pub(super) fn push_column(on: &mut Vec<(u64, Range<u16>)>, line: u64, column: u16) {
    match on.last_mut() {
        Some((last, range)) if *last == line && range.end == column => range.end += 1,
        _ => on.push((line, column..column + 1)),
    }
}

pub(super) fn begins_an_address(letters: &[(char, Edge)]) -> bool {
    FOUND_IN_TEXT.iter().any(|scheme| {
        letters.len() > scheme.len()
            && letters
                .iter()
                .zip(scheme.chars())
                .all(|((letter, _), wanted)| *letter == wanted)
    })
}

pub(super) fn address_around(letters: &[(char, Edge)], place: usize) -> Option<Range<usize>> {
    let is_of_an_address = |letter: char| {
        !letter.is_whitespace() && !letter.is_control() && !"\"'`<>|\\^{}│".contains(letter)
    };

    let start = place
        - letters[..place]
            .iter()
            .rev()
            .take(LONGEST_ADDRESS)
            .take_while(|(letter, _)| is_of_an_address(*letter))
            .count();
    let end = place
        + letters[place..]
            .iter()
            .take(LONGEST_ADDRESS)
            .take_while(|(letter, _)| is_of_an_address(*letter))
            .count();

    let first = (start..=place.min(end))
        .rev()
        .find(|at| *at < end && begins_an_address(&letters[*at..end]))?;
    let mut last = end;
    let count = |wanted: char| {
        letters[first..end]
            .iter()
            .filter(|(letter, _)| *letter == wanted)
            .count()
    };
    let mut round = count(')').saturating_sub(count('('));
    let mut square = count(']').saturating_sub(count('['));

    while last > first {
        let spare = match letters[last - 1].0 {
            ')' => &mut round,
            ']' => &mut square,
            letter if ENDS_NO_ADDRESS.contains(letter) => &mut 1,
            _ => break,
        };

        if *spare == 0 {
            break;
        }

        *spare -= 1;
        last -= 1;
    }

    (first..last).contains(&place).then_some(first..last)
}

fn held_in(row: &Row, into: &mut Vec<Held>) {
    into.clear();

    let mut before: Option<Place> = None;

    for (column, cell) in (0..).zip(row.cells()) {
        if cell.letter != PLACEHOLDER {
            before = None;
            continue;
        }

        let more = row.more(column);
        let place = Place::named_by(
            number_in(cell.foreground),
            more.map_or(0, |more| number_in(more.underline)),
            more.map_or("", |more| more.joined.as_str()),
            before,
        );

        match into.last_mut() {
            Some(last)
                if before.is_some()
                    && last.column + last.count == column
                    && place
                        == (Place {
                            column: last.place.column + u32::from(last.count),
                            ..last.place
                        }) =>
            {
                last.count += 1;
            }

            _ => into.push(Held {
                place,
                column,
                count: 1,
            }),
        }

        before = Some(place);
    }
}

fn number_in(colour: Colour) -> u32 {
    match colour.kind() {
        ColourKind::Default => 0,
        ColourKind::Indexed(index) => u32::from(index),
        ColourKind::Direct(colour @ Rgb { .. }) => id_in(colour),
    }
}

fn highlights_on(
    line: u64,
    columns: u16,
    selection: Option<&Selection>,
    matches: &[Match],
    match_shown: usize,
    pointed: Option<&LinkSeen>,
) -> Vec<Highlight> {
    let mut highlights = Vec::new();

    if let Some(columns) = selection.and_then(|selection| selection.on(line, columns)) {
        highlights.push(Highlight {
            columns,
            reason: Reason::Selected,
        });
    }

    let first = matches.partition_point(|found| found.to.line.cmp(&line) == Ordering::Less);

    for (place, found) in (first..).zip(&matches[first..]) {
        if found.from.line > line {
            break;
        }

        if let Some(columns) = found.on(line, columns) {
            highlights.push(Highlight {
                columns,
                reason: if place == match_shown {
                    Reason::FoundHere
                } else {
                    Reason::Found
                },
            });
        }
    }

    for (on, columns) in pointed.iter().flat_map(|link| &link.on) {
        if *on == line {
            highlights.push(Highlight {
                columns: columns.clone(),
                reason: Reason::Pointed,
            });
        }
    }

    highlights
}
