use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use vibeterm_core::KeyEvent;

use crate::{Chord, Meeting, chord::met_best};

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Sent(BTreeMap<Chord, String>);

impl Sent {
    pub fn iter(&self) -> impl Iterator<Item = (Chord, &str)> {
        self.0.iter().map(|(chord, text)| (*chord, text.as_str()))
    }

    pub fn by(&self, event: &KeyEvent, action_met: Option<Meeting>) -> Option<&str> {
        met_best(self.iter(), event)
            .filter(|(meeting, _)| Some(*meeting) >= action_met)
            .map(|(_, text)| text)
    }

    pub fn has(&self, chord: Chord) -> bool {
        self.0.contains_key(&chord)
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
}
