use std::sync::Arc;

use vibeterm_config::{CursorMotion, CursorSpeed};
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
    Lock,
    Together,
    Paste,
    Open,
    Folder,
    SplitRight,
    SplitDown,
    Globe,
    Pencil,
    Trash,
    Pointer,
    Scroll,
    Restart,
    Fetch,
    Arc { from: u8, length: u8 },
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
    Scrollbar(PaneId),
    Landing,
    LandingEdge,
    Picked,
    Palette,
    Ring,
    Answer,
    Of(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    Across,
    Down,
    Both,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Entrance {
    Settings,
    SettingsTab,
    GroundOfTheSettings,
    Page(u64),
    Question,
    Rename,
    Search,
    Palette,
    Menu,
    Message,
    Address,
    Tab(TabId),
    GroundOfATab(TabId),
    MarkOfATab(TabId),
    MarkOfTheSettings,
    OpenTab,
    Pane(PaneId),
    PaneEdge(PaneId),
    Scrollbar(PaneId),
    Command(PaneId),
    NewLines(PaneId),
    Row(u64),
    List,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coming {
    pub who: Entrance,
    pub from: (f32, f32),
    pub at: (f32, f32),
    pub width: Option<f32>,
    pub waits: f32,
    pub reach: f32,
    pub fades: bool,
    pub is_held: bool,
    pub is_there: bool,
}

impl Icon {
    pub const PARTS_OF_A_RING: u8 = 48;
    pub const RING: Self = Self::Arc {
        from: 0,
        length: Self::PARTS_OF_A_RING,
    };

    pub fn share_of_a_ring(percent: u8) -> Self {
        let parts = u16::from(percent.min(100)) * u16::from(Self::PARTS_OF_A_RING);

        Self::Arc {
            from: 0,
            length: parts.div_ceil(100) as u8,
        }
    }
}

impl Coming {
    pub const fn from(who: Entrance, from: (f32, f32)) -> Self {
        Self {
            who,
            from,
            at: (0.0, 0.0),
            width: None,
            waits: 0.0,
            reach: f32::MAX,
            fades: true,
            is_held: false,
            is_there: false,
        }
    }

    pub const fn at(self, at: (f32, f32)) -> Self {
        Self { at, ..self }
    }

    pub const fn unfolding(self, width: f32) -> Self {
        Self {
            width: Some(width),
            ..self
        }
    }

    pub const fn after(self, waits: f32) -> Self {
        Self { waits, ..self }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lettered {
    pub family: Arc<str>,
    pub points: f32,
    pub weight: u16,
    pub bold_weight: u16,
    pub bold: Option<Arc<str>>,
    pub features: Arc<[([u8; 4], u16)]>,
    pub letter_spacing: f32,
    pub line_spacing: f32,
    pub joins: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub row: usize,
    pub column: usize,
    pub text: String,
    pub colour: Rgb,
    pub is_bold: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Moving {
    Gliding {
        who: Glider,
        along: Along,
        rect: Rect,
        tint: Tint,
        radius: f32,
        is_held: bool,
    },
    Joined {
        who: Glider,
        rect: Rect,
        tint: Tint,
        behind: Rgb,
        radius: f32,
        foot: f32,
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
    Orbit {
        rect: Rect,
        tint: Tint,
        behind: Rgb,
    },
    Card {
        who: Glider,
        rect: Rect,
        tint: Tint,
        edge: Rgb,
        radius: f32,
        width: f32,
        reach: f32,
    },
    ClipTo(Glider),
    Hop {
        stops: Vec<Rect>,
        tint: Tint,
        motion: CursorMotion,
        speed: CursorSpeed,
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
    Named {
        rect: Rect,
        family: Arc<str>,
        tint: Tint,
        behind: Rgb,
    },
    Specimen {
        rect: Rect,
        words: Vec<Word>,
        lettered: Lettered,
        behind: Rgb,
        opacity: f32,
    },
    ClipTo(Option<Rect>),
    Moving(Moving),
}
