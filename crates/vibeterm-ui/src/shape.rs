use vibeterm_config::CursorMotion;
use vibeterm_core::Rgb;

use crate::{PaneId, Rect, Size, TabId};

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
    Scrollbar(PaneId),
    Landing,
    LandingEdge,
    Picked,
    Ring,
    Answer,
    Of(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    Across,
    Down,
    Both,
    Size,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Entrance {
    Settings,
    Nav,
    Page(u64),
    Question,
    Search,
    Palette,
    Message,
    Bar,
    Tabs,
    Tab(TabId),
    Watched(TabId),
    Tag(TabId),
    Tip(TabId),
    List,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coming {
    pub who: Entrance,
    pub from: (f32, f32),
    pub at: (f32, f32),
    pub reach: f32,
    pub fades: bool,
    pub is_held: bool,
}

impl Coming {
    pub const fn from(who: Entrance, from: (f32, f32)) -> Self {
        Self {
            who,
            from,
            at: (0.0, 0.0),
            reach: f32::MAX,
            fades: true,
            is_held: false,
        }
    }

    pub const fn at(self, at: (f32, f32)) -> Self {
        Self { at, ..self }
    }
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
        is_held: bool,
    },
    Joined {
        who: Glider,
        rect: Rect,
        tint: Tint,
        behind: Rgb,
        radius: f32,
        is_held: bool,
    },
    Ring {
        who: Glider,
        rect: Rect,
        tint: Tint,
        radius: f32,
        width: f32,
    },
    Glow {
        who: u64,
        rect: Rect,
        tint: Tint,
        radius: f32,
        is_on: bool,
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
    Enter(Coming),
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
