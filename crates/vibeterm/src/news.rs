use std::{
    sync::mpsc::{Receiver, Sender, channel},
    time::Instant,
};

use vibeterm_ui::{Host, PaneId, TabId};
use vibeterm_vt::Event;
use vibeterm_wayland::Waker;

use crate::{
    app::Moved, error::Error, house::WindowId, loaded::Loaded, scrollback::ScrollbackReady,
    searching::Everywhere, seeking::Sought,
};

#[derive(Debug)]
pub enum News {
    Said {
        pane: PaneId,
        event: Event,
    },
    Ended {
        pane: PaneId,
        code: Option<i32>,
    },
    Asks {
        pane: PaneId,
        asked: Option<Asked>,
    },
    HidesInput(PaneId),
    FolderChanged {
        pane: PaneId,
    },
    IsOn {
        pane: PaneId,
        host: Option<Host>,
    },
    Found {
        pane: PaneId,
        serial: u64,
        found: Option<usize>,
    },
    FoundEverywhere(Box<Everywhere>),
    Sought(Box<Sought>),
    Scrollback(Box<ScrollbackReady>),
    Saved(Box<Loaded>),
    IsDark(bool),
    IsStill(bool),
    Pressed(Pressed),
    NoticeClosed(NoticeClosed),
    IsOpaque,
    CannotDraw(Error),
    HandOver {
        tab: TabId,
        to: WindowId,
    },
    HasGone(TabId),
    CameIn(Box<Moved>),
    IsHidden(bool),
    IsHeard(bool),
    HasChanged,
    AskedFor(u64),
    HandedOver {
        at: Instant,
    },
}

impl News {
    pub fn pane(&self) -> Option<PaneId> {
        match self {
            Self::Said { pane, .. }
            | Self::Ended { pane, .. }
            | Self::Asks { pane, .. }
            | Self::HidesInput(pane)
            | Self::IsOn { pane, .. }
            | Self::FolderChanged { pane }
            | Self::NoticeClosed(NoticeClosed { pane, .. }) => Some(*pane),

            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub by: String,
    pub said: String,
    pub line: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pressed {
    pub pane: PaneId,
    pub id: Option<String>,
    pub is_reported: bool,
    pub token: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeClosed {
    pub pane: PaneId,
    pub id: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Herald {
    news: Sender<News>,
    waker: Option<Waker>,
}

impl Herald {
    pub fn to(waker: Waker) -> (Self, Receiver<News>) {
        let (news, heard) = channel();

        (
            Self {
                news,
                waker: Some(waker),
            },
            heard,
        )
    }

    #[cfg(test)]
    pub fn silent() -> (Self, Receiver<News>) {
        let (news, heard) = channel();

        (Self { news, waker: None }, heard)
    }

    pub fn tell(&self, news: News) {
        if self.news.send(news).is_ok()
            && let Some(waker) = &self.waker
        {
            waker.wake();
        }
    }
}
