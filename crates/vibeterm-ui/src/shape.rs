use vibeterm_core::Rgb;

use crate::Rect;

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
    Check,
    Undo,
    Copy,
    Dot,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Fill {
        rect: Rect,
        tint: Tint,
        radius: f32,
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
}
