use std::{cmp::Reverse, collections::HashSet, ops::Range};

use regex::{Regex, RegexBuilder};

use super::{
    Found, LinkSeen, Terminal, finding::MOST_FOUND, searching::PATTERN_SIZE_LIMIT,
    viewing::push_column,
};
use crate::{Edge, Span};

pub const MOST_OWN_PATTERNS: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnPattern {
    pub name: String,
    pub pattern: String,
    pub leads_to: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct OwnPatterns(Vec<Compiled>);

#[derive(Clone, Debug)]
struct Compiled {
    said: OwnPattern,
    regex: Regex,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassedOver {
    pub name: String,
    pub why: Unfit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unfit {
    NotAPattern,
    TooLarge,
    MatchesNothing,
    PastTheMost,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnSeen {
    pub link: LinkSeen,
    pub leads_to: Option<Leading>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leading {
    pub place: String,
    pub put_in: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeenLines {
    lines: Vec<SeenLine>,
    shown: Range<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SeenLine {
    text: String,
    cells: Vec<SeenCell>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SeenCell {
    byte: usize,
    at: Edge,
    width: u16,
}

struct Met {
    bytes: Range<usize>,
    pattern: usize,
    put_in: Option<String>,
}

impl PartialEq for OwnPatterns {
    fn eq(&self, other: &Self) -> bool {
        self.0
            .iter()
            .map(|compiled| &compiled.said)
            .eq(other.0.iter().map(|compiled| &compiled.said))
    }
}

impl OwnPatterns {
    pub fn of(said: impl IntoIterator<Item = OwnPattern>) -> (Self, Vec<PassedOver>) {
        let mut compiled: Vec<Compiled> = Vec::new();
        let mut passed_over = Vec::new();

        for said in said {
            let fit = compile(&said.pattern).and_then(|regex| {
                (compiled.len() < MOST_OWN_PATTERNS)
                    .then_some(regex)
                    .ok_or(Unfit::PastTheMost)
            });

            match fit {
                Ok(regex) => compiled.push(Compiled { said, regex }),
                Err(why) => passed_over.push(PassedOver {
                    name: said.name,
                    why,
                }),
            }
        }

        compiled.sort_by(|one, other| one.said.name.cmp(&other.said.name));

        (Self(compiled), passed_over)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn put_among(
        &self,
        seen: &SeenLines,
        only_leading: bool,
        mut found: Vec<Found>,
    ) -> Vec<Found> {
        let mut own = Vec::new();
        let mut taken: HashSet<(u64, u16)> = HashSet::new();

        for line in &seen.lines {
            for met in self.met_on(&line.text, only_leading) {
                let mut on = line.columns_of(&met.bytes);

                on.retain(|(line, _)| seen.shown.contains(line));

                if on.is_empty() || own.len() >= MOST_FOUND {
                    continue;
                }

                taken.extend(
                    on.iter()
                        .flat_map(|(line, columns)| columns.clone().map(|column| (*line, column))),
                );
                own.push(Found::Own(OwnSeen {
                    link: LinkSeen {
                        address: line.text[met.bytes].to_owned(),
                        on,
                    },
                    leads_to: self.0[met.pattern]
                        .said
                        .leads_to
                        .clone()
                        .zip(met.put_in)
                        .map(|(place, put_in)| Leading { place, put_in }),
                }));
            }
        }

        if own.is_empty() {
            return found;
        }

        let is_free = |on: &[(u64, Range<u16>)]| {
            !on.iter().any(|(line, columns)| {
                columns
                    .clone()
                    .any(|column| taken.contains(&(*line, column)))
            })
        };

        found.retain_mut(|found| match found {
            Found::Address(link) | Found::Commit(link) => is_free(&link.on),

            Found::Path(paths) => {
                paths.retain(|path| is_free(&path.on));
                !paths.is_empty()
            }

            Found::Own(_) => true,
        });
        found.append(&mut own);
        found.sort_by_key(Found::begins_at);
        found
    }

    fn met_on(&self, text: &str, only_leading: bool) -> Vec<Met> {
        let mut met: Vec<Met> = Vec::new();

        for (place, compiled) in self.0.iter().enumerate() {
            let leads = compiled.said.leads_to.is_some();

            if only_leading && !leads {
                continue;
            }

            met.extend(
                compiled
                    .regex
                    .captures_iter(text)
                    .filter_map(|captures| {
                        let whole = captures.get(0).filter(|whole| !whole.is_empty())?;
                        let group = captures.get(1).unwrap_or(whole);

                        Some(Met {
                            bytes: whole.range(),
                            pattern: place,
                            put_in: leads.then(|| group.as_str().to_owned()),
                        })
                    })
                    .take(MOST_FOUND),
            );
        }

        met.sort_by_key(|met| (met.bytes.start, Reverse(met.bytes.end), met.pattern));

        let mut free_from = 0;

        met.retain(|met| {
            let is_free = met.bytes.start >= free_from;

            if is_free {
                free_from = met.bytes.end;
            }

            is_free
        });

        met
    }
}

impl SeenLine {
    fn columns_of(&self, bytes: &Range<usize>) -> Vec<(u64, Range<u16>)> {
        let first = self
            .cells
            .partition_point(|cell| cell.byte <= bytes.start)
            .saturating_sub(1);
        let mut on = Vec::new();

        for cell in self.cells[first..]
            .iter()
            .take_while(|cell| cell.byte < bytes.end)
        {
            for column in cell.at.column..cell.at.column + cell.width {
                push_column(&mut on, cell.at.line, column);
            }
        }

        on
    }
}

impl Terminal {
    pub fn lines_seen(&self) -> SeenLines {
        let mut lines = Vec::new();

        self.for_each_line_seen(|_, letters| {
            lines.push(self.seen_line(letters));
            true
        });

        SeenLines {
            lines,
            shown: self.lines_shown(),
        }
    }

    fn seen_line(&self, letters: &[(char, Edge)]) -> SeenLine {
        let mut line = SeenLine::default();
        let mut length = 0;

        for (letter, at) in letters {
            let Some(row) = self.row_of(at.line) else {
                continue;
            };
            let joined = row.more(at.column).map_or("", |more| &*more.joined);
            let is_wide = row
                .cells()
                .get(usize::from(at.column))
                .is_some_and(|cell| cell.span == Span::Two);

            line.cells.push(SeenCell {
                byte: line.text.len(),
                at: *at,
                width: 1 + u16::from(is_wide),
            });
            line.text.push(*letter);
            line.text.push_str(joined);

            if *letter != ' ' || !joined.is_empty() {
                length = line.text.len();
            }
        }

        line.text.truncate(length);
        line.cells.retain(|cell| cell.byte < length);
        line
    }
}

fn compile(pattern: &str) -> Result<Regex, Unfit> {
    let regex = RegexBuilder::new(pattern)
        .size_limit(PATTERN_SIZE_LIMIT)
        .dfa_size_limit(PATTERN_SIZE_LIMIT)
        .build()
        .map_err(|error| match error {
            regex::Error::CompiledTooBig(_) => Unfit::TooLarge,
            _ => Unfit::NotAPattern,
        })?;

    if regex.is_match("") {
        return Err(Unfit::MatchesNothing);
    }

    Ok(regex)
}
