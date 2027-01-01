use std::{fmt, iter, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::{Chord, Error, Result};

const MOST: usize = 4;
const THEN: char = '>';

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Strokes {
    first: Chord,
    then: [Option<Chord>; MOST - 1],
}

impl Strokes {
    pub const fn first(self) -> Chord {
        self.first
    }

    pub fn iter(self) -> impl Iterator<Item = Chord> {
        iter::once(self.first).chain(self.then.into_iter().flatten())
    }

    pub fn alone(self) -> Option<Chord> {
        self.then[0].is_none().then_some(self.first)
    }

    pub fn stroke(self, place: usize) -> Option<Chord> {
        self.iter().nth(place)
    }

    pub fn written_up_to(self, strokes: usize) -> String {
        self.iter()
            .take(strokes)
            .map(|chord| chord.to_string())
            .collect::<Vec<String>>()
            .join(&THEN.to_string())
    }
}

impl From<Chord> for Strokes {
    fn from(first: Chord) -> Self {
        Self {
            first,
            then: [None; MOST - 1],
        }
    }
}

impl fmt::Display for Strokes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.written_up_to(MOST))
    }
}

impl FromStr for Strokes {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let refused = || Error::NotAChord {
            text: text.to_owned(),
        };

        let mut before_the_last = Vec::new();
        let mut from = 0;

        for (at, _) in text.match_indices(THEN) {
            if let Ok(chord) = text[from..at].parse::<Chord>() {
                before_the_last.push(chord);
                from = at + THEN.len_utf8();
            }
        }

        let last = &text[from..];

        if !before_the_last.is_empty() && last.trim().is_empty() {
            return Err(Error::StrokeMissing {
                text: text.to_owned(),
            });
        }

        let last: Chord = last.parse().map_err(|_| refused())?;

        if before_the_last.len() >= MOST {
            return Err(Error::TooManyStrokes {
                text: text.to_owned(),
            });
        }

        let mut strokes = before_the_last.into_iter().chain(iter::once(last));

        let first = strokes.next().ok_or_else(refused)?;

        Ok(Self {
            first,
            then: std::array::from_fn(|_| strokes.next()),
        })
    }
}

impl TryFrom<String> for Strokes {
    type Error = Error;

    fn try_from(text: String) -> Result<Self> {
        text.parse()
    }
}

impl From<Strokes> for String {
    fn from(strokes: Strokes) -> Self {
        strokes.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::Strokes;
    use crate::{Chord, Error};

    fn read(text: &str) -> Strokes {
        text.parse().unwrap()
    }

    fn strokes_of(text: &str) -> Vec<String> {
        read(text).iter().map(|chord| chord.to_string()).collect()
    }

    #[test]
    fn strokes_are_parted_by_a_sign_and_read_back_as_they_are_written() {
        for (text, wanted) in [
            ("ctrl+a>c", vec!["ctrl+a", "c"]),
            ("ctrl+a>>", vec!["ctrl+a", ">"]),
            (">>>", vec![">", ">"]),
            ("ctrl+a>ctrl+>", vec!["ctrl+a", "ctrl+>"]),
            (
                "ctrl+>>shift+page-up>f2>>",
                vec!["ctrl+>", "shift+page-up", "f2", ">"],
            ),
        ] {
            assert_eq!(strokes_of(text), wanted, "{text}");
            assert_eq!(read(text).to_string(), text);
            assert_eq!(read(&read(text).to_string()), read(text));
        }

        assert_eq!(read(" Ctrl+A > c "), read("ctrl+a>c"));
        assert_eq!(read("ctrl+a > >"), read("ctrl+a>>"));
    }

    #[test]
    fn a_sign_parts_strokes_only_where_a_whole_one_stands_before_it() {
        for text in [">", "ctrl+>", "ctrl+shift+>", " > "] {
            let chord: Chord = text.parse().unwrap();

            assert_eq!(read(text).alone(), Some(chord), "{text}");
        }

        assert_eq!(read("ctrl+a>c").alone(), None);
        assert_eq!(read("ctrl+a>c").first(), "ctrl+a".parse::<Chord>().unwrap());
    }

    #[test]
    fn what_is_no_run_of_strokes_is_refused_for_what_is_wrong_with_it() {
        let refused = |text: &str| text.parse::<Strokes>().unwrap_err();

        assert!(matches!(refused("a>b>c>d>e"), Error::TooManyStrokes { .. }));

        for text in ["ctrl+a>", "a>b> "] {
            assert!(
                matches!(refused(text), Error::StrokeMissing { .. }),
                "{text:?}"
            );
        }

        for text in ["", " ", "ctrl+", "a>>b", "a>bogus", "bogus>a", "a>ctrl"] {
            assert!(matches!(refused(text), Error::NotAChord { .. }), "{text:?}");
        }

        assert_eq!(read("a>b>c>d").iter().count(), 4);
    }
}
