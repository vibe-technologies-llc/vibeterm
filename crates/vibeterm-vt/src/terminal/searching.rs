use std::{mem, ops::Range};

use regex::{Regex, RegexBuilder};

use super::{Scroll, Terminal, viewing::Line};
use crate::{By, Edge, Match, Row, Span};

const CELLS_IN_A_PIECE: usize = 64 * 1024;
const MOST_MATCHES: usize = 10_000;
const MOST_REGEX_LINE_CELLS: usize = 64 * 1024;
pub(super) const PATTERN_SIZE_LIMIT: usize = 1 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchOptions {
    pub minds_case: bool,
    pub whole_words: bool,
    pub is_regex: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineFound {
    pub at: Match,
    pub text: String,
    pub marked: Range<usize>,
}

#[derive(Clone, Copy, Debug)]
struct Letter {
    letter: char,
    at: Edge,
    past: Edge,
}

#[derive(Clone, Copy, Debug)]
struct CellSpan {
    byte_start: usize,
    byte_end: usize,
    at: Edge,
    past: Edge,
}

#[derive(Clone, Debug, Default)]
struct RegexLine {
    text: String,
    spans: Vec<CellSpan>,
    is_cut: bool,
}

impl RegexLine {
    fn clear(&mut self) {
        self.text.clear();
        self.spans.clear();
        self.is_cut = false;
    }

    fn retain_from(&mut self, first: u64) {
        let Some(keep) = self.spans.iter().position(|span| span.at.line >= first) else {
            self.clear();
            return;
        };

        if keep == 0 {
            return;
        }

        let cut = self.spans[keep].byte_start;

        self.text.drain(..cut);
        self.spans.drain(..keep);

        for span in &mut self.spans {
            span.byte_start -= cut;
            span.byte_end -= cut;
        }
    }

    fn push_plain(&mut self, text: &str, letters: impl Iterator<Item = (u8, Edge, Edge)>) {
        if self.is_cut {
            return;
        }

        let room = MOST_REGEX_LINE_CELLS - self.spans.len();
        let taken = text.len().min(room);
        let begins = self.text.len();

        self.is_cut = taken < text.len();
        self.text.push_str(&text[..taken]);
        self.spans.extend(
            (begins..)
                .zip(letters)
                .take(taken)
                .map(|(byte, (_, at, past))| CellSpan {
                    byte_start: byte,
                    byte_end: byte + 1,
                    at,
                    past,
                }),
        );
    }

    fn push_row(&mut self, line: u64, row: &Row) {
        if self.is_cut {
            return;
        }

        let used = if row.goes_on {
            row.cells().len()
        } else {
            row.used()
        };

        for (column, cell) in (0..).zip(&row.cells()[..used]) {
            if !matches!(cell.span, Span::One | Span::Two) {
                continue;
            }

            if self.spans.len() >= MOST_REGEX_LINE_CELLS {
                self.is_cut = true;
                break;
            }

            let byte_start = self.text.len();

            self.text.push(cell.letter);

            if let Some(more) = row.more(column) {
                self.text.push_str(&more.joined);
            }

            let byte_end = self.text.len();

            self.spans.push(CellSpan {
                byte_start,
                byte_end,
                at: Edge { line, column },
                past: Edge {
                    line,
                    column: column + 1 + u16::from(cell.span == Span::Two),
                },
            });
        }
    }
}

#[derive(Clone, Debug)]
enum Matcher {
    Empty,
    Invalid,
    Plain {
        wanted: Vec<char>,
        minds_case: bool,
        carry: Vec<Letter>,
        prev_was_word: bool,
    },
    Regex {
        pattern: Regex,
        line: RegexLine,
        unmatched: Vec<RegexLine>,
    },
}

#[derive(Clone, Debug)]
pub struct Searching {
    matcher: Matcher,
    whole_words: bool,
    era: Option<u64>,
    next_line: u64,
    end: u64,
    matches: Vec<Match>,
}

impl Searching {
    pub fn new(wanted: &str) -> Self {
        Self::with(wanted, SearchOptions::default())
    }

    pub fn with(wanted: &str, options: SearchOptions) -> Self {
        let matcher = if wanted.is_empty() {
            Matcher::Empty
        } else if options.is_regex {
            let minds_case = options.minds_case || has_typed_capital(wanted);

            RegexBuilder::new(wanted)
                .case_insensitive(!minds_case)
                .size_limit(PATTERN_SIZE_LIMIT)
                .dfa_size_limit(PATTERN_SIZE_LIMIT)
                .build()
                .map_or(Matcher::Invalid, |pattern| Matcher::Regex {
                    pattern,
                    line: RegexLine::default(),
                    unmatched: Vec::new(),
                })
        } else {
            let minds_case = options.minds_case || wanted.chars().any(char::is_uppercase);
            let wanted = wanted
                .chars()
                .map(|letter| fold(letter, minds_case))
                .collect();

            Matcher::Plain {
                wanted,
                minds_case,
                carry: Vec::new(),
                prev_was_word: false,
            }
        };

        Self {
            matcher,
            whole_words: options.whole_words,
            era: None,
            next_line: 0,
            end: 0,
            matches: Vec::new(),
        }
    }

    pub fn is_valid(&self) -> bool {
        !matches!(self.matcher, Matcher::Invalid)
    }

    pub fn has_unmatched_lines(&self) -> bool {
        matches!(&self.matcher, Matcher::Regex { unmatched, .. } if !unmatched.is_empty())
    }

    pub fn match_lines(&mut self, is_wanted: impl Fn() -> bool) {
        let Matcher::Regex {
            pattern, unmatched, ..
        } = &mut self.matcher
        else {
            return;
        };

        for line in mem::take(unmatched) {
            find_regex(
                pattern,
                &line,
                self.whole_words,
                &is_wanted,
                &mut self.matches,
            );
        }
    }

    fn reset_carry(&mut self) {
        match &mut self.matcher {
            Matcher::Plain {
                carry,
                prev_was_word,
                ..
            } => {
                carry.clear();
                *prev_was_word = false;
            }

            Matcher::Regex {
                line, unmatched, ..
            } => {
                line.clear();
                unmatched.clear();
            }

            Matcher::Empty | Matcher::Invalid => {}
        }
    }

    fn retain_from(&mut self, first: u64) {
        match &mut self.matcher {
            Matcher::Plain {
                carry,
                prev_was_word,
                ..
            } => {
                let before = carry.len();

                carry.retain(|letter| letter.at.line >= first);

                if carry.len() < before {
                    *prev_was_word = false;
                }
            }

            Matcher::Regex { line, .. } => line.retain_from(first),
            Matcher::Empty | Matcher::Invalid => {}
        }
    }

    fn finish_line(&mut self) {
        match &mut self.matcher {
            Matcher::Plain {
                wanted,
                carry,
                prev_was_word,
                ..
            } => {
                if !carry.is_empty() {
                    find_plain(
                        wanted,
                        self.whole_words,
                        carry,
                        prev_was_word,
                        true,
                        &mut self.matches,
                    );
                    carry.clear();
                }

                *prev_was_word = false;
            }

            Matcher::Regex {
                line, unmatched, ..
            } => set_aside(line, unmatched),

            Matcher::Empty | Matcher::Invalid => {}
        }
    }

    fn push_row(&mut self, line_number: u64, row: &Row) {
        match &mut self.matcher {
            Matcher::Plain {
                minds_case, carry, ..
            } => {
                let used = if row.goes_on {
                    row.cells().len()
                } else {
                    row.used()
                };
                let has_more = !row.more.is_empty();

                for (column, cell) in (0..).zip(&row.cells()[..used]) {
                    if !matches!(cell.span, Span::One | Span::Two) {
                        continue;
                    }

                    let at = Edge {
                        line: line_number,
                        column,
                    };
                    let past = Edge {
                        line: line_number,
                        column: column + 1 + u16::from(cell.span == Span::Two),
                    };

                    carry.push(Letter {
                        letter: fold(cell.letter, *minds_case),
                        at,
                        past,
                    });

                    if has_more
                        && cell.has_more
                        && let Some(more) = row.more(column)
                    {
                        for joined in more.joined.chars() {
                            carry.push(Letter {
                                letter: fold(joined, *minds_case),
                                at,
                                past,
                            });
                        }
                    }
                }
            }

            Matcher::Regex { line, .. } => line.push_row(line_number, row),
            Matcher::Empty | Matcher::Invalid => {}
        }
    }

    fn push_plain(&mut self, line_number: u64, text: &str) {
        let letters = (0..).zip(text.bytes()).map(|(column, letter)| {
            let edge = |column| Edge {
                line: line_number,
                column,
            };

            (letter, edge(column), edge(column + 1))
        });

        match &mut self.matcher {
            Matcher::Plain {
                minds_case, carry, ..
            } => carry.extend(letters.map(|(letter, at, past)| Letter {
                letter: char::from(if *minds_case {
                    letter
                } else {
                    letter.to_ascii_lowercase()
                }),
                at,
                past,
            })),

            Matcher::Regex { line, .. } => line.push_plain(text, letters),
            Matcher::Empty | Matcher::Invalid => {}
        }
    }

    fn flush_piece(&mut self, at_end: bool) {
        match &mut self.matcher {
            Matcher::Plain {
                wanted,
                carry,
                prev_was_word,
                ..
            } => {
                if carry.is_empty() {
                    return;
                }

                let mut letters = mem::take(carry);

                let left = find_plain(
                    wanted,
                    self.whole_words,
                    &letters,
                    prev_was_word,
                    at_end,
                    &mut self.matches,
                );

                if !at_end {
                    *carry = letters.split_off(left);
                }
            }

            Matcher::Regex {
                line, unmatched, ..
            } => {
                if at_end {
                    set_aside(line, unmatched);
                }
            }

            Matcher::Empty | Matcher::Invalid => {}
        }
    }
}

impl Terminal {
    pub fn search(&mut self, wanted: &str) -> usize {
        self.search_with(wanted, SearchOptions::default())
            .unwrap_or(0)
    }

    pub fn search_with(&mut self, wanted: &str, options: SearchOptions) -> Option<usize> {
        if wanted.is_empty() {
            self.stop_searching();
            return Some(0);
        }

        let mut searching = Searching::with(wanted, options);

        if !searching.is_valid() {
            self.stop_searching();
            return None;
        }

        while self.search_a_piece(&mut searching) {
            searching.match_lines(|| true);
        }

        Some(self.take_matches(searching))
    }

    pub fn search_a_piece(&self, searching: &mut Searching) -> bool {
        self.search_up_to(searching, CELLS_IN_A_PIECE)
    }

    pub fn search_up_to(&self, searching: &mut Searching, cells: usize) -> bool {
        if matches!(searching.matcher, Matcher::Empty | Matcher::Invalid) {
            searching.matches.clear();
            return false;
        }

        let cells = cells.max(1);
        let first = self.first_line_kept();

        if searching.era != Some(self.lines_era) {
            searching.era = Some(self.lines_era);
            searching.next_line = first;
            searching.end = self.line_past_the_screen();
            searching.matches.clear();
            searching.reset_carry();
        } else if searching.next_line < first {
            searching.next_line = first;
            searching.reset_carry();
        } else {
            searching.retain_from(first);
        }

        let end = searching.end;

        if searching.next_line >= end {
            return false;
        }

        let columns = usize::from(self.settings.size.columns.get());
        let mut unpacked = Row::default();
        let mut seen = 0;

        while searching.next_line < end && seen < cells {
            let line = searching.next_line;

            searching.next_line += 1;

            let Some(kept) = self.line_as_kept(line, &mut unpacked) else {
                searching.finish_line();
                continue;
            };

            seen += columns;

            match kept {
                Line::Plain { text, .. } => searching.push_plain(line, text),
                Line::Whole(row) => searching.push_row(line, row),
            }

            if !kept.goes_on() {
                searching.finish_line();
            }
        }

        let at_end = searching.next_line >= end;

        searching.flush_piece(at_end);
        !at_end
    }

    pub fn take_matches(&mut self, mut searching: Searching) -> usize {
        searching.match_lines(|| true);

        if matches!(searching.matcher, Matcher::Empty | Matcher::Invalid)
            || searching.era != Some(self.lines_era)
        {
            self.matches.clear();
            self.match_shown = 0;
            return 0;
        }

        let first = self.first_line_kept();
        let end = self.line_past_the_screen();

        searching
            .matches
            .retain(|found| found.from.line >= first && found.to.line < end);

        let over = searching.matches.len().saturating_sub(MOST_MATCHES);

        searching.matches.drain(..over);
        self.matches = searching.matches;

        if self.marker.as_ref().is_some_and(|marker| marker.seeks) {
            self.show_the_match_under_the_marker();
        } else {
            self.match_shown = self.matches.len().saturating_sub(1);
            self.show_the_match();
        }

        self.matches.len()
    }

    pub fn go_to_a_match(&mut self, is_forward: bool) -> bool {
        let Some(at) = self.marker.as_ref().map(|marker| marker.at) else {
            return false;
        };
        let first = self.first_line_kept();
        let end = self.line_past_the_screen();

        let from = self
            .matches
            .partition_point(|found| found.from.line < first);
        let past = self.matches.partition_point(|found| found.from.line < end);

        let kept = &self.matches[from..past];

        let found = if is_forward {
            kept.get(kept.partition_point(|found| found.from <= at))
                .or_else(|| kept.first())
        } else {
            kept[..kept.partition_point(|found| found.from < at)]
                .last()
                .or_else(|| kept.last())
        };
        let Some(found) = found.map(|found| found.from) else {
            return false;
        };

        let to = self.letter_under(found);

        self.lead_the_marker(to, false);
        true
    }

    pub(super) fn show_the_match_under_the_marker(&mut self) {
        let Some(marker) = self.marker.as_ref().filter(|marker| marker.seeks) else {
            return;
        };
        let at = marker.at;
        let place = self.matches.partition_point(|found| found.to <= at);

        self.match_shown = if self
            .matches
            .get(place)
            .is_some_and(|found| found.from <= at)
        {
            place
        } else {
            self.matches.len()
        };
    }

    pub fn lines_found(&self, mut searching: Searching, most: usize) -> (usize, Vec<LineFound>) {
        searching.match_lines(|| true);

        if searching.era != Some(self.lines_era) {
            return (0, Vec::new());
        }

        let first = self.first_line_kept();
        let mut found = searching.matches;

        found.retain(|found| found.from.line >= first);

        let count = found.len();

        found.dedup_by_key(|found| found.from.line);

        let lines = found
            .into_iter()
            .rev()
            .take(most)
            .filter_map(|found| self.line_found(found))
            .collect();

        (count, lines)
    }

    fn line_found(&self, at: Match) -> Option<LineFound> {
        const BEFORE_IT: usize = 32;
        const LONGEST: usize = 240;

        let line = self.whole_line(at.from.line)?.letters;
        let marked = line.partition_point(|(_, letter)| *letter < at.from)
            ..line.partition_point(|(_, letter)| *letter < at.to);

        let written = line
            .iter()
            .rposition(|(letter, _)| !matches!(letter, ' ' | '\0'))
            .map_or(0, |last| last + 1)
            .max(marked.end);
        let letters: Vec<char> = line[..written]
            .iter()
            .map(|(letter, _)| if *letter == '\0' { ' ' } else { *letter })
            .collect();

        let blank = letters.iter().take_while(|letter| **letter == ' ').count();
        let cut = blank
            .max(marked.start.saturating_sub(BEFORE_IT))
            .min(marked.start);

        let is_cut = cut > blank;
        let text = is_cut
            .then_some('…')
            .into_iter()
            .chain(letters.into_iter().skip(cut).take(LONGEST))
            .collect();
        let moved = |place: usize| (place - cut + usize::from(is_cut)).min(LONGEST);

        Some(LineFound {
            at,
            text,
            marked: moved(marked.start)..moved(marked.end),
        })
    }

    pub fn show_and_select(&mut self, found: Match) {
        let rows = u64::from(self.settings.size.rows.get());

        self.go_to_the_line(found.from.line.saturating_sub(rows / 3));
        self.select_between(found.from, found.to, By::Letter);
    }

    pub fn matches(&self) -> &[Match] {
        &self.matches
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

    fn line_past_the_screen(&self) -> u64 {
        self.first_line_on_screen() + u64::from(self.settings.size.rows.get())
    }

    fn first_line_kept(&self) -> u64 {
        if self.is_alternate {
            0
        } else {
            self.history.first_line()
        }
    }
}

fn find_plain(
    wanted: &[char],
    whole_words: bool,
    letters: &[Letter],
    prev_was_word: &mut bool,
    is_line_end: bool,
    matches: &mut Vec<Match>,
) -> usize {
    let length = wanted.len();
    let mut place = 0;

    while place + length <= letters.len() {
        if whole_words && !is_line_end && place + length == letters.len() {
            break;
        }

        let is_here = letters[place..]
            .iter()
            .zip(wanted)
            .all(|(seen, wanted)| seen.letter == *wanted);

        if !is_here {
            place += 1;
            continue;
        }

        if whole_words {
            let left_is_word = if place > 0 {
                is_word_letter(letters[place - 1].letter)
            } else {
                *prev_was_word
            };
            let right_is_word = letters
                .get(place + length)
                .is_some_and(|letter| is_word_letter(letter.letter));

            if left_is_word || right_is_word {
                place += 1;
                continue;
            }
        }

        matches.push(Match {
            from: letters[place].at,
            to: letters[place + length - 1].past,
        });
        place += length;
    }

    trim_matches(matches);

    if is_line_end {
        *prev_was_word = false;
    } else if place > 0 {
        *prev_was_word = is_word_letter(letters[place - 1].letter);
    }

    place
}

fn set_aside(line: &mut RegexLine, unmatched: &mut Vec<RegexLine>) {
    let whole = mem::take(line);

    if !whole.spans.is_empty() {
        unmatched.push(whole);
    }
}

fn find_regex(
    pattern: &Regex,
    line: &RegexLine,
    whole_words: bool,
    is_wanted: &impl Fn() -> bool,
    matches: &mut Vec<Match>,
) {
    for found in pattern.find_iter(&line.text).take_while(|_| is_wanted()) {
        if found.is_empty() {
            continue;
        }

        if whole_words {
            let left_is_word = line.text[..found.start()]
                .chars()
                .next_back()
                .is_some_and(is_word_letter);
            let right_is_word = line.text[found.end()..]
                .chars()
                .next()
                .is_some_and(is_word_letter);

            if left_is_word || right_is_word {
                continue;
            }
        }

        let first = line
            .spans
            .partition_point(|span| span.byte_end <= found.start());
        let last = line
            .spans
            .partition_point(|span| span.byte_start < found.end())
            .saturating_sub(1);

        if first <= last && last < line.spans.len() {
            matches.push(Match {
                from: line.spans[first].at,
                to: line.spans[last].past,
            });
        }
    }

    trim_matches(matches);
}

fn trim_matches(matches: &mut Vec<Match>) {
    if matches.len() > MOST_MATCHES * 2 {
        let over = matches.len() - MOST_MATCHES;

        matches.drain(..over);
    }
}

fn is_word_letter(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn has_typed_capital(pattern: &str) -> bool {
    let mut chars = pattern.chars().peekable();

    while let Some(letter) = chars.next() {
        if letter == '\\' {
            if let Some(escaped) = chars.next()
                && matches!(escaped, 'p' | 'P')
                && chars.peek() == Some(&'{')
            {
                for inside in chars.by_ref() {
                    if inside == '}' {
                        break;
                    }
                }
            }

            continue;
        }

        if letter.is_uppercase() {
            return true;
        }
    }

    false
}

fn fold(letter: char, minds_case: bool) -> char {
    if minds_case {
        letter
    } else {
        letter.to_lowercase().next().unwrap_or(letter)
    }
}
