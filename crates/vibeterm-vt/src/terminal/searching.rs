use std::mem;

use super::{Scroll, Terminal};
use crate::{Edge, Match, Span};

const CELLS_IN_A_PIECE: usize = 64 * 1024;
const MOST_MATCHES: usize = 10_000;

#[derive(Clone, Copy, Debug)]
struct Letter {
    letter: char,
    at: Edge,
    past: Edge,
}

#[derive(Clone, Debug)]
pub struct Searching {
    wanted: Vec<char>,
    minds_case: bool,
    era: Option<u64>,
    next_line: u64,
    end: u64,
    carry: Vec<Letter>,
    matches: Vec<Match>,
}

impl Searching {
    pub fn new(wanted: &str) -> Self {
        let minds_case = wanted.chars().any(char::is_uppercase);
        let wanted = wanted
            .chars()
            .map(|letter| fold(letter, minds_case))
            .collect();

        Self {
            wanted,
            minds_case,
            era: None,
            next_line: 0,
            end: 0,
            carry: Vec::new(),
            matches: Vec::new(),
        }
    }

    fn folded(&self, letter: char) -> char {
        fold(letter, self.minds_case)
    }

    fn find_in(&mut self, letters: &[Letter]) -> usize {
        let length = self.wanted.len();
        let mut place = 0;

        while place + length <= letters.len() {
            let is_here = letters[place..]
                .iter()
                .zip(&self.wanted)
                .all(|(seen, wanted)| seen.letter == *wanted);

            if !is_here {
                place += 1;
                continue;
            }

            self.matches.push(Match {
                from: letters[place].at,
                to: letters[place + length - 1].past,
            });
            place += length;
        }

        if self.matches.len() > MOST_MATCHES * 2 {
            let over = self.matches.len() - MOST_MATCHES;

            self.matches.drain(..over);
        }

        place
    }
}

impl Terminal {
    pub fn search(&mut self, wanted: &str) -> usize {
        if wanted.is_empty() {
            self.stop_searching();
            return 0;
        }

        let mut searching = Searching::new(wanted);

        while self.search_a_piece(&mut searching) {}

        self.take_matches(searching)
    }

    pub fn search_a_piece(&self, searching: &mut Searching) -> bool {
        self.search_up_to(searching, CELLS_IN_A_PIECE)
    }

    pub fn search_up_to(&self, searching: &mut Searching, cells: usize) -> bool {
        if searching.wanted.is_empty() {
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
            searching.carry.clear();
        } else if searching.next_line < first {
            searching.next_line = first;
            searching.carry.clear();
        } else {
            searching.carry.retain(|letter| letter.at.line >= first);
        }

        let end = searching.end;

        if searching.next_line >= end {
            return false;
        }

        let mut letters = mem::take(&mut searching.carry);
        let mut seen = 0;

        while searching.next_line < end && seen < cells {
            let line = searching.next_line;

            searching.next_line += 1;

            let Some(row) = self.row_of(line) else {
                searching.find_in(&letters);
                letters.clear();
                continue;
            };

            seen += row.cells().len();

            for (column, cell) in (0..).zip(row.cells()) {
                if matches!(cell.span, Span::One | Span::Two) {
                    let at = Edge { line, column };
                    let past = Edge {
                        line,
                        column: column + 1 + u16::from(cell.span == Span::Two),
                    };

                    letters.push(Letter {
                        letter: searching.folded(cell.letter),
                        at,
                        past,
                    });
                }
            }

            if !row.goes_on {
                searching.find_in(&letters);
                letters.clear();
            }
        }

        if !letters.is_empty() {
            let left = searching.find_in(&letters);

            if searching.next_line < end {
                searching.carry = letters.split_off(left);
            }
        }

        searching.next_line < end
    }

    pub fn take_matches(&mut self, mut searching: Searching) -> usize {
        if searching.wanted.is_empty() || searching.era != Some(self.lines_era) {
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
        self.match_shown = self.matches.len().saturating_sub(1);
        self.show_the_match();
        self.matches.len()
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

fn fold(letter: char, minds_case: bool) -> char {
    if minds_case {
        letter
    } else {
        letter.to_lowercase().next().unwrap_or(letter)
    }
}
