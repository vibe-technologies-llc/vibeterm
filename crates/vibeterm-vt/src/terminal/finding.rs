use std::{collections::HashMap, ops::Range, sync::Arc};

use super::{
    LinkSeen, OwnSeen, Terminal,
    viewing::{address_around, begins_an_address, push_column},
};
use crate::{Edge, Link};

const PARTS_WORDS: &str = " \t\"'`|<>│";
const PARTS_NAMES: &str = "()[]{},;=";
const ENDS_NO_NAME: &str = ".,:;!?";
const LONGEST_PATH: usize = 512;
pub(super) const MOST_FOUND: usize = 1024;
const MOST_WORDS: usize = 16_384;
const ROWS_BESIDE: u64 = 4;
const SHORTEST_COMMIT: usize = 7;
const LONGEST_COMMIT: usize = 40;

type Letters = [(char, Edge)];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathSeen {
    pub path: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub on: Vec<(u64, Range<u16>)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Address(LinkSeen),
    Path(Vec<PathSeen>),
    Commit(LinkSeen),
    Own(OwnSeen),
}

impl Found {
    pub(super) fn begins_at(&self) -> Option<(u64, u16)> {
        let on = match self {
            Self::Address(link) | Self::Commit(link) => &link.on,
            Self::Path(paths) => &paths.first()?.on,
            Self::Own(own) => &own.link.on,
        };

        on.first().map(|(line, columns)| (*line, columns.start))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Said {
    path: Range<usize>,
    whole: Range<usize>,
    line: Option<u32>,
    column: Option<u32>,
}

impl Terminal {
    pub fn paths_at(&self, line: u64, column: u16) -> Vec<PathSeen> {
        let here = Edge { line, column };
        let Some(whole) = self.whole_line(line) else {
            return Vec::new();
        };

        let Some(place) = whole.letters.iter().position(|(_, edge)| *edge == here) else {
            return Vec::new();
        };

        paths_around(&whole.letters, place)
    }

    pub fn everything_found(&self) -> Vec<Found> {
        let mut found = Vec::new();

        self.for_each_line_seen(|lines, letters| {
            self.find_links_named(lines, &mut found);
            find_in_text(letters, &mut found);
            found.len() < MOST_FOUND
        });

        let shown = self.lines_shown();

        found.retain_mut(|found| {
            let on = match found {
                Found::Address(link) | Found::Commit(link) => vec![&mut link.on],
                Found::Path(paths) => paths.iter_mut().map(|path| &mut path.on).collect(),
                Found::Own(own) => vec![&mut own.link.on],
            };

            on.into_iter().all(|on| {
                on.retain(|(line, _)| shown.contains(line));
                !on.is_empty()
            })
        });
        found
    }

    pub(super) fn lines_shown(&self) -> Range<u64> {
        let first = self.first_line_seen();

        first..first + u64::from(self.size().rows.get())
    }

    pub(super) fn for_each_line_seen(&self, mut visit: impl FnMut(Range<u64>, &Letters) -> bool) {
        let shown = self.lines_shown();
        let near = shown.start.saturating_sub(ROWS_BESIDE)..shown.end + ROWS_BESIDE;
        let mut next = shown.start;

        while next < shown.end {
            let Some(whole) = self.whole_line(next) else {
                break;
            };
            let last = whole.letters.last().map_or(next, |(_, edge)| edge.line);
            let start = whole
                .letters
                .partition_point(|(_, edge)| edge.line < near.start);
            let stop = whole
                .letters
                .partition_point(|(_, edge)| edge.line < near.end);
            let lines = next..(last + 1).min(shown.end);

            if !visit(lines, &whole.letters[start..stop]) {
                break;
            }

            next = last.max(next) + 1;
        }
    }

    fn find_links_named(&self, lines: Range<u64>, found: &mut Vec<Found>) {
        let mut links: Vec<LinkSeen> = Vec::new();
        let mut told_apart: HashMap<*const Link, usize> = HashMap::new();
        let mut named: HashMap<Arc<Link>, usize> = HashMap::new();

        for line in lines {
            let Some(row) = self.row_of(line) else {
                continue;
            };

            for column in 0..self.size().columns.get() {
                let Some(link) = row.more(column).and_then(|more| more.link.as_ref()) else {
                    continue;
                };

                let known = told_apart.get(&Arc::as_ptr(link)).copied().or_else(|| {
                    link.id.as_ref()?;
                    named.get(link).copied()
                });
                let place = known.unwrap_or_else(|| {
                    links.push(LinkSeen {
                        address: link.address.clone(),
                        on: Vec::new(),
                    });
                    links.len() - 1
                });

                if known.is_none() {
                    named.insert(Arc::clone(link), place);
                }

                told_apart.insert(Arc::as_ptr(link), place);
                push_column(&mut links[place].on, line, column);
            }

            if links.len() >= MOST_FOUND {
                break;
            }
        }

        let left = MOST_FOUND.saturating_sub(found.len());

        found.extend(links.into_iter().take(left).map(Found::Address));
    }
}

fn find_in_text(letters: &Letters, found: &mut Vec<Found>) {
    let mut place = 0;
    let mut has_no_address_before = 0;
    let mut words = 0;

    while place < letters.len() && found.len() < MOST_FOUND && words < MOST_WORDS {
        if parts_names(letters[place].0) {
            place += 1;
            continue;
        }

        words += 1;

        let address = if place < has_no_address_before {
            None
        } else {
            let end = around(letters, place, parts_words).end;

            has_no_address_before = end;

            (place..end)
                .filter(|start| begins_an_address(&letters[*start..end]))
                .find_map(|start| address_around(letters, start))
        };

        if let Some(address) = address {
            place = address.end.max(place + 1);
            has_no_address_before = place;
            found.push(Found::Address(LinkSeen {
                address: text_of(&letters[address.clone()]),
                on: columns_of(&letters[address]),
            }));
            continue;
        }

        let name = around(letters, place, parts_names);
        let text = text_of(&letters[name.clone()]);

        if is_a_commit(&text) {
            found.push(Found::Commit(LinkSeen {
                address: text,
                on: columns_of(&letters[name.clone()]),
            }));
        } else {
            let paths: Vec<PathSeen> = paths_around(letters, place)
                .into_iter()
                .filter(|path| path.line.is_some() || path.path.contains(['/', '.']))
                .collect();

            if !paths.is_empty() {
                found.push(Found::Path(paths));
            }
        }

        place = name.end.max(place + 1);
    }
}

fn paths_around(letters: &Letters, place: usize) -> Vec<PathSeen> {
    let mut said: Vec<Said> = Vec::new();

    said.extend(quoted_around(letters, place));

    for parts in [parts_words, parts_names] {
        let word = around(letters, place, parts);

        if word.is_empty() || word.len() > LONGEST_PATH {
            continue;
        }

        said.extend(with_a_place(letters, word.clone()));
        said.push(trimmed(letters, word));
    }

    let mut paths: Vec<PathSeen> = Vec::new();

    for said in said {
        if !said.whole.contains(&place) {
            continue;
        }

        let path = text_of(&letters[said.path.clone()]);
        let of_a_change = ["a/", "b/"]
            .iter()
            .find_map(|side| path.strip_prefix(side))
            .map(str::to_owned);

        for path in [Some(path), of_a_change].into_iter().flatten() {
            let seen = PathSeen {
                path,
                line: said.line,
                column: said.column,
                on: columns_of(&letters[said.whole.clone()]),
            };

            if names_something(&seen.path) && !paths.contains(&seen) {
                paths.push(seen);
            }
        }
    }

    paths
}

fn quoted_around(letters: &Letters, place: usize) -> Option<Said> {
    let near = &letters[..(place + LONGEST_PATH).min(letters.len())];
    let first = place.saturating_sub(LONGEST_PATH);

    let quote = near[first..place]
        .iter()
        .rev()
        .map(|(letter, _)| *letter)
        .find(|letter| is_a_quote(*letter))?;
    let is_closing = |(letter, _): &(char, Edge)| *letter == quote;

    let start = first + near[first..place].iter().rposition(is_closing)? + 1;
    let end = place + near[place..].iter().position(is_closing)?;
    let is_opened = near[first..start]
        .iter()
        .filter(|letter| is_closing(letter))
        .count()
        % 2
        == 1;

    if !is_opened || end - start > LONGEST_PATH || start == end {
        return None;
    }

    let said_after: String = letters[end + 1..]
        .iter()
        .take(16)
        .map(|(letter, _)| *letter)
        .collect();

    Some(Said {
        line: said_after
            .strip_prefix(", line ")
            .map(|rest| rest.trim_start_matches(|letter: char| !letter.is_ascii_digit()))
            .and_then(|rest| number_at_the_start(rest).map(|(number, _)| number)),
        path: start..end,
        whole: start..end,
        column: None,
    })
}

fn with_a_place(letters: &Letters, word: Range<usize>) -> Option<Said> {
    let text: Vec<char> = letters[word.clone()]
        .iter()
        .map(|(letter, _)| *letter)
        .collect();
    let number_from = |from: usize| -> Option<(u32, usize)> {
        let rest: String = text.get(from..)?.iter().take(10).collect();

        number_at_the_start(&rest).map(|(number, length)| (number, from + length))
    };

    for (at, letter) in text.iter().enumerate().skip(1) {
        let (between, closes) = match letter {
            ':' => (':', None),
            '(' => (',', Some(')')),
            _ => continue,
        };
        let Some((line, end)) = number_from(at + 1) else {
            continue;
        };

        let column = (text.get(end) == Some(&between))
            .then(|| number_from(end + 1))
            .flatten();
        let end = column.map_or(end, |(_, end)| end);

        let is_ended = match closes {
            Some(closes) => text.get(end) == Some(&closes),
            None => text.get(end).is_none_or(|letter| !letter.is_alphanumeric()),
        };

        if is_ended {
            return Some(Said {
                path: word.start..word.start + at,
                whole: word.start..word.start + end + usize::from(closes.is_some()),
                line: Some(line),
                column: column.map(|(column, _)| column),
            });
        }
    }

    None
}

fn trimmed(letters: &Letters, word: Range<usize>) -> Said {
    let count = letters[word.clone()]
        .iter()
        .rev()
        .take_while(|(letter, _)| ENDS_NO_NAME.contains(*letter))
        .count();
    let path = word.start..word.end - count;

    Said {
        whole: path.clone(),
        path,
        line: None,
        column: None,
    }
}

fn number_at_the_start(text: &str) -> Option<(u32, usize)> {
    let length = text.bytes().take_while(u8::is_ascii_digit).count();

    text[..length].parse().ok().map(|number| (number, length))
}

fn around(letters: &Letters, place: usize, parts: fn(char) -> bool) -> Range<usize> {
    let is_within = |(letter, _): &&(char, Edge)| !parts(*letter);
    let before = letters[..place]
        .iter()
        .rev()
        .take(LONGEST_PATH)
        .take_while(is_within)
        .count();
    let after = letters[place..]
        .iter()
        .take(LONGEST_PATH)
        .take_while(is_within)
        .count();

    if after == 0 {
        place..place
    } else {
        place - before..place + after
    }
}

fn parts_words(letter: char) -> bool {
    letter.is_control() || letter == '\u{a0}' || PARTS_WORDS.contains(letter)
}

fn parts_names(letter: char) -> bool {
    parts_words(letter) || PARTS_NAMES.contains(letter)
}

fn is_a_quote(letter: char) -> bool {
    matches!(letter, '"' | '\'' | '`')
}

fn names_something(path: &str) -> bool {
    path.chars().any(|letter| !matches!(letter, '.' | '/')) && !path.chars().any(char::is_control)
}

fn is_a_commit(word: &str) -> bool {
    (SHORTEST_COMMIT..=LONGEST_COMMIT).contains(&word.len())
        && word
            .bytes()
            .all(|letter| matches!(letter, b'0'..=b'9' | b'a'..=b'f'))
        && word.bytes().any(|letter| letter.is_ascii_digit())
        && word.bytes().any(|letter| letter.is_ascii_lowercase())
}

fn text_of(letters: &Letters) -> String {
    letters.iter().map(|(letter, _)| letter).collect()
}

fn columns_of(letters: &Letters) -> Vec<(u64, Range<u16>)> {
    let mut on = Vec::new();

    for (_, edge) in letters {
        push_column(&mut on, edge.line, edge.column);
    }

    on
}
