use vibeterm_core::{KeyEvent, Modifiers};

use crate::{Arrived, Carried, Dragged};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Clipboard {
    Clipboard,
    Primary,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sides {
    pub left: bool,
    pub right: bool,
    pub top: bool,
    pub bottom: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct States {
    pub is_maximized: bool,
    pub is_full_screen: bool,
    pub is_active: bool,
    pub is_suspended: bool,
    pub tiled: Sides,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Can {
    pub maximize: bool,
    pub minimize: bool,
    pub show_a_menu: bool,
}

impl Default for Can {
    fn default() -> Self {
        Self {
            maximize: true,
            minimize: true,
            show_a_menu: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Configured {
    pub serial: u32,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub states: States,
    pub can: Can,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
    Back,
    Forward,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pointed {
    Moved {
        x: f64,
        y: f64,
    },
    Pressed {
        button: PointerButton,
        at: u32,
    },
    Released {
        button: PointerButton,
    },
    Scrolled {
        across: f64,
        down: f64,
        is_smooth: bool,
    },
    Lifted,
    Left,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Touched {
    Down { id: i32, x: f64, y: f64, at: u32 },
    Moved { id: i32, x: f64, y: f64 },
    Up { id: i32 },
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Configured(Configured),
    Scaled(u32),
    CloseAsked,
    Seen,
    Presented { nanoseconds: u64 },
    Focused(bool),
    Key(KeyEvent),
    Held(Modifiers),
    Pointer(Pointed),
    Touch(Touched),
    Composing { text: String },
    Committed { text: String },
    Arrived(Arrived),
    Carried(Carried),
    Dragged(Dragged),
    Offered { at: Option<(f64, f64)> },
}

impl Event {
    pub(crate) fn is_composed(&self) -> bool {
        matches!(self, Self::Composing { .. } | Self::Committed { .. })
    }
}
