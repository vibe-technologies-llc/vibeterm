use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};
use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};

use crate::{Error, Result};

const HELD: [(&str, Modifiers); 4] = [
    ("ctrl", Modifiers::CONTROL),
    ("alt", Modifiers::ALT),
    ("shift", Modifiers::SHIFT),
    ("super", Modifiers::SUPER),
];
const NAMED: [(&str, Key); 18] = [
    ("enter", Key::Enter),
    ("tab", Key::Tab),
    ("backspace", Key::Backspace),
    ("escape", Key::Escape),
    ("insert", Key::Insert),
    ("delete", Key::Delete),
    ("home", Key::Home),
    ("end", Key::End),
    ("page-up", Key::PageUp),
    ("page-down", Key::PageDown),
    ("up", Key::Up),
    ("down", Key::Down),
    ("left", Key::Left),
    ("right", Key::Right),
    ("menu", Key::Menu),
    ("space", Key::Letter(' ')),
    ("plus", Key::Letter('+')),
    ("minus", Key::Letter('-')),
];
const LAST_FUNCTION: u8 = 35;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Chord {
    pub held: Modifiers,
    pub key: Key,
}

impl Chord {
    pub const fn new(held: Modifiers, key: Key) -> Self {
        Self { held, key }
    }

    pub fn is_struck_by(self, event: &KeyEvent) -> bool {
        if event.stroke == Stroke::Release {
            return false;
        }

        let held = event.modifiers.without_locks();

        if held == self.held && event.key == self.key {
            return true;
        }

        let Key::Letter(wanted) = self.key else {
            return false;
        };

        let is_latin = matches!(event.key, Key::Letter(letter) if letter.is_ascii());
        let by_place = !is_latin && event.on_a_latin_layout == Some(wanted);
        let by_what_is_typed = event.shifted == Some(wanted)
            && held.has(Modifiers::SHIFT)
            && (held & !Modifiers::SHIFT) == (self.held & !Modifiers::SHIFT);

        held == self.held && by_place || by_what_is_typed
    }
}

impl fmt::Display for Chord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, modifier) in HELD {
            if self.held.has(modifier) {
                write!(formatter, "{name}+")?;
            }
        }

        if let Some((name, _)) = NAMED.iter().find(|(_, key)| *key == self.key) {
            return formatter.write_str(name);
        }

        match self.key {
            Key::Letter(letter) => write!(formatter, "{letter}"),
            Key::Function(number) => write!(formatter, "f{number}"),
            _ => Ok(()),
        }
    }
}

impl FromStr for Chord {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        let refused = || Error::NotAChord {
            text: text.to_owned(),
        };

        let lower = text.trim().to_lowercase();
        let mut held = Modifiers::NONE;
        let mut rest = lower.as_str();

        while let Some((modifier, after)) = HELD.iter().find_map(|(name, modifier)| {
            rest.strip_prefix(name)
                .and_then(|after| after.strip_prefix('+'))
                .map(|after| (*modifier, after))
        }) {
            held |= modifier;
            rest = after;
        }

        let mut letters = rest.chars();

        let key = match (letters.next(), letters.next()) {
            (None, _) => return Err(refused()),
            (Some(letter), None) if !letter.is_whitespace() => Key::Letter(letter),

            _ => NAMED
                .iter()
                .find(|(name, _)| *name == rest)
                .map(|(_, key)| *key)
                .or_else(|| {
                    rest.strip_prefix('f')
                        .and_then(|number| number.parse().ok())
                        .filter(|number| (1..=LAST_FUNCTION).contains(number))
                        .map(Key::Function)
                })
                .ok_or_else(refused)?,
        };

        Ok(Self { held, key })
    }
}

impl TryFrom<String> for Chord {
    type Error = Error;

    fn try_from(text: String) -> Result<Self> {
        text.parse()
    }
}

impl From<Chord> for String {
    fn from(chord: Chord) -> Self {
        chord.to_string()
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Key, KeyEvent, Modifiers};

    use super::Chord;

    fn read(text: &str) -> Chord {
        text.parse().unwrap()
    }

    #[test]
    fn a_chord_reads_back_as_it_was_written() {
        for text in [
            "ctrl+shift+c",
            "alt+1",
            "ctrl+page-up",
            "f11",
            "ctrl+plus",
            "ctrl+minus",
            "super+space",
            "ctrl+,",
        ] {
            assert_eq!(read(text).to_string(), text);
        }

        assert_eq!(read(" Shift+CTRL+C "), read("ctrl+shift+c"));
    }

    #[test]
    fn what_is_no_chord_is_refused() {
        for text in ["", "ctrl+", "ctrl", "hyper+c", "f0", "f99", "ctrl+cc", " "] {
            assert!(text.parse::<Chord>().is_err(), "{text:?}");
        }
    }

    #[test]
    fn a_chord_is_struck_by_its_key_on_any_layout() {
        let copy = read("ctrl+shift+c");
        let held = Modifiers::CONTROL | Modifiers::SHIFT;
        let cyrillic = KeyEvent {
            on_a_latin_layout: Some('c'),
            ..KeyEvent::pressed(Key::Letter('с'), held)
        };
        let dvorak = KeyEvent {
            on_a_latin_layout: Some('c'),
            ..KeyEvent::pressed(Key::Letter('j'), held)
        };
        let with_num_lock = KeyEvent::pressed(Key::Letter('c'), held | Modifiers::NUM_LOCK);

        assert!(copy.is_struck_by(&with_num_lock));
        assert!(copy.is_struck_by(&cyrillic));
        assert!(!copy.is_struck_by(&dvorak));
        assert!(!copy.is_struck_by(&KeyEvent::pressed(Key::Letter('c'), Modifiers::CONTROL)));
    }

    #[test]
    fn a_letter_typed_with_shift_strikes_a_chord_that_names_it() {
        let plus = KeyEvent {
            shifted: Some('+'),
            ..KeyEvent::pressed(Key::Letter('='), Modifiers::CONTROL | Modifiers::SHIFT)
        };

        assert!(read("ctrl+plus").is_struck_by(&plus));
    }
}
