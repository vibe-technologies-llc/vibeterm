mod bounded;
mod change;
mod chord;
mod config;
#[cfg(test)]
mod docs;
mod error;
mod features;
mod font_size;
mod keys;
mod migration;
mod opacity;
mod sent;
mod stranger;
mod themes;

pub use crate::{
    bounded::{Length, Spacing, Thickness, WheelLines},
    change::{Change, Said},
    chord::Chord,
    config::{
        Config, Cursor, CursorMotion, CursorShape, CursorSpeed, Font, Hinting, PasteWarning,
        RightClick, ScrollbarShown, Settings, Terminal, Window,
    },
    error::{Error, Result},
    features::{Families, Features},
    font_size::FontSize,
    keys::{Action, Chords, Keys},
    opacity::Opacity,
    sent::Sent,
    stranger::Stranger,
    themes::Themes,
};
