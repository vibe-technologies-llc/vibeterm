mod bounded;
mod change;
mod chord;
mod config;
mod dimming;
#[cfg(test)]
mod docs;
mod error;
mod features;
mod font_size;
mod hosts;
mod keys;
mod menu;
mod migration;
mod opacity;
mod overrides;
mod patterns;
mod sent;
mod stranger;
mod strokes;
mod themes;
mod waiting;

pub use crate::{
    bounded::{Length, Spacing, Thickness, WheelLines},
    change::{Change, Said},
    chord::{Chord, Meeting},
    config::{
        Bell, Config, Cursor, CursorMotion, CursorShape, CursorSpeed, Font, Hinting, PasteWarning,
        RightClick, ScrollbarShown, Settings, Start, TabStripShown, TabStyle, TabsAt, Terminal,
        Window,
    },
    dimming::Dimming,
    error::{Error, Result},
    features::{Families, Features},
    font_size::FontSize,
    hosts::{HostColour, HostRule, Hosts},
    keys::{Action, Bound, Chords, Keys},
    menu::{Menu, MenuItem, When},
    opacity::Opacity,
    overrides::Overrides,
    patterns::{Pattern, Patterns},
    sent::Sent,
    stranger::Stranger,
    strokes::Strokes,
    themes::Themes,
    waiting::{Does, Next, Waiting},
};
