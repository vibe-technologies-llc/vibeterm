use vibeterm_config::CursorMotion;
use vibeterm_core::Rgb;

use crate::{Rect, Size, TabId};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub colour: Rgb,
    pub opacity: f32,
}

impl Tint {
    pub const fn solid(colour: Rgb) -> Self {
        Self {
            colour,
            opacity: 1.0,
        }
    }

    pub const fn faded(self, opacity: f32) -> Self {
        Self {
            opacity: self.opacity * opacity,
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Icon {
    Close,
    Plus,
    Minus,
    Minimize,
    Maximize,
    Restore,
    Settings,
    Search,
    Up,
    Down,
    Left,
    Check,
    Undo,
    Copy,
    Look,
    Font,
    Cursor,
    Window,
    Terminal,
    Keys,
    Called,
    NotEqual,
    Arrow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gaps {
    pub shown: f32,
    pub step: f32,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Glider {
    Lens,
    Section,
    Island,
    Thumb(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    Across,
    Down,
    Size,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Entrance {
    Settings,
    Question,
    Search,
    Message,
    Bar,
    Tabs,
    Tag(TabId),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lifted {
    pub edge: Rgb,
    pub width: f32,
    pub reach: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Moving {
    Gliding {
        who: Glider,
        along: Along,
        rect: Rect,
        tint: Tint,
        radius: f32,
        lifted: Option<Lifted>,
    },
    ClipTo(Glider),
    Unclip,
    Sweep {
        rect: Rect,
        tint: Tint,
        radius: f32,
    },
    Orbit {
        rect: Rect,
        tint: Tint,
    },
    Spinner {
        x: f32,
        y: f32,
        tint: Tint,
        behind: Rgb,
    },
    Hop {
        stops: Vec<Rect>,
        tint: Tint,
        motion: CursorMotion,
    },
    Enter {
        who: Entrance,
        from: (f32, f32),
    },
    Entered,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Fill {
        rect: Rect,
        tint: Tint,
        radius: f32,
    },
    Light {
        rect: Rect,
        tint: Tint,
        radius: f32,
        middle: f32,
        reach: f32,
        gaps: Option<Gaps>,
    },
    Border {
        rect: Rect,
        tint: Tint,
        radius: f32,
        width: f32,
    },
    Shadow {
        rect: Rect,
        reach: f32,
        tint: Tint,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        size: Size,
        tint: Tint,
        behind: Rgb,
        is_bold: bool,
    },
    Icon {
        rect: Rect,
        icon: Icon,
        tint: Tint,
        behind: Rgb,
    },
    ClipTo(Option<Rect>),
    Moving(Moving),
}
