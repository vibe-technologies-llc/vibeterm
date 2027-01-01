use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use vibeterm_core::KeyEvent;

use crate::{Chord, Meeting, Strokes, chord::met_best};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Sent(BTreeMap<Strokes, String>);

impl Sent {
    pub fn iter(&self) -> impl Iterator<Item = (Strokes, &str)> {
        self.0
            .iter()
            .map(|(strokes, text)| (*strokes, text.as_str()))
    }

    pub fn by(&self, event: &KeyEvent, action_met: Option<Meeting>) -> Option<&str> {
        met_best(self.alone(), event)
            .filter(|(meeting, _)| Some(*meeting) >= action_met)
            .map(|(_, text)| text)
    }

    pub fn met_by(&self, event: &KeyEvent) -> Option<Meeting> {
        met_best(self.alone(), event).map(|(meeting, _)| meeting)
    }

    pub fn longer(&self) -> impl Iterator<Item = (Strokes, &str)> {
        self.iter().filter(|(strokes, _)| strokes.alone().is_none())
    }

    fn alone(&self) -> impl Iterator<Item = (Chord, &str)> {
        self.iter()
            .filter_map(|(strokes, text)| Some((strokes.alone()?, text)))
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Key, KeyEvent, Modifiers};

    use super::Sent;
    use crate::Meeting;

    fn equals() -> KeyEvent {
        KeyEvent {
            shifted: Some('+'),
            ..KeyEvent::pressed(Key::Letter('='), Modifiers::CONTROL | Modifiers::SHIFT)
        }
    }

    #[test]
    fn what_is_sent_by_the_chord_met_best_is_sent() {
        let sent: Sent =
            toml::from_str("\"ctrl+plus\" = \"sign\"\n\"ctrl+shift+=\" = \"written\"\n").unwrap();

        assert_eq!(sent.by(&equals(), None), Some("written"));
    }

    #[test]
    fn what_is_sent_gives_way_only_to_an_action_met_better() {
        let sent: Sent = toml::from_str("\"ctrl+plus\" = \"sign\"\n").unwrap();

        assert_eq!(sent.by(&equals(), Some(Meeting::AsWritten)), None);
        assert_eq!(
            sent.by(&equals(), Some(Meeting::ByShiftedSign)),
            Some("sign")
        );
        assert_eq!(
            sent.by(&equals(), Some(Meeting::ByLatinPlace)),
            Some("sign")
        );
        assert_eq!(sent.by(&equals(), None), Some("sign"));
    }

    #[test]
    fn what_is_sent_by_several_strokes_is_not_sent_by_the_first() {
        let sent: Sent = toml::from_str("\"ctrl+shift+=>x\" = \"long\"\n").unwrap();

        assert_eq!(sent.by(&equals(), None), None);
        assert_eq!(sent.met_by(&equals()), None);
        assert_eq!(
            sent.longer()
                .map(|(strokes, text)| (strokes.to_string(), text))
                .collect::<Vec<_>>(),
            [("ctrl+shift+=>x".to_owned(), "long")]
        );
    }
}
