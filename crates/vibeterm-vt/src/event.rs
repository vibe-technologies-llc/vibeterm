use std::{path::PathBuf, time::Duration};

use vibeterm_core::NamedPointer;

use crate::Status;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Titled(String),
    Rang,
    Notified(Notification),
    NotificationClosed {
        id: String,
    },
    Progressed(Progress),
    StatusChanged(Option<Status>),
    CommandEnded {
        line: Option<String>,
        took: Duration,
        code: Option<i32>,
    },
    Copied {
        to: Clipboard,
        text: String,
    },
    Pointed(Option<NamedPointer>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub host: String,
    pub path: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clipboard {
    Clipboard,
    Primary,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Progress {
    #[default]
    None,
    Percent(u8),
    Failed(u8),
    Going,
    Paused(u8),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Urgency {
    Low,
    #[default]
    Normal,
    Critical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Occasion {
    #[default]
    Always,
    WhenUnfocused,
    WhenUnseen,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notification {
    pub id: Option<String>,
    pub title: String,
    pub body: String,
    pub urgency: Urgency,
    pub occasion: Occasion,
    pub is_reported_when_pressed: bool,
    pub is_reported_when_closed: bool,
}
