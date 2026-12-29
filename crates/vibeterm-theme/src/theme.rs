use serde::{Deserialize, Serialize};
use vibeterm_core::Rgb;

use crate::palette;

const NAMED: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Appearance {
    Dark,
    Light,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Theme {
    pub appearance: Appearance,
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Rgb,
    pub selection: Rgb,
    pub accent: Rgb,
    pub normal: [Rgb; NAMED],
    pub bright: [Rgb; NAMED],
}

impl Theme {
    pub fn indexed(&self, index: u8) -> Rgb {
        let place = usize::from(index);

        match place {
            0..NAMED => self.normal[place],
            _ if place < 2 * NAMED => self.bright[place - NAMED],
            _ => palette::beyond_the_named(index),
        }
    }
}
