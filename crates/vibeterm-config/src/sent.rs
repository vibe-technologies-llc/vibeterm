use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use vibeterm_core::KeyEvent;

use crate::Chord;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Sent(BTreeMap<Chord, String>);

impl Sent {
    pub fn iter(&self) -> impl Iterator<Item = (Chord, &str)> {
        self.0.iter().map(|(chord, text)| (*chord, text.as_str()))
    }

    pub fn by(&self, event: &KeyEvent) -> Option<&str> {
        self.0
            .iter()
            .find(|(chord, _)| chord.is_struck_by(event))
            .map(|(_, text)| text.as_str())
    }

    pub fn has(&self, chord: Chord) -> bool {
        self.0.contains_key(&chord)
    }
}
