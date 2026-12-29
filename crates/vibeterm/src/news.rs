use std::sync::mpsc::{Receiver, Sender, channel};

use vibeterm_ui::{PaneId, TabId};
use vibeterm_vt::Event;
use vibeterm_wayland::Waker;

use crate::{app::Moved, error::Error, house::WindowId, loaded::Loaded};

#[derive(Debug)]
pub enum News {
    Said { pane: PaneId, event: Event },
    Ended(PaneId),
    Saved(Box<Loaded>),
    IsDark(bool),
    IsStill(bool),
    Pressed(Pressed),
    IsOpaque,
    CannotDraw(Error),
    HandOver { tab: TabId, to: WindowId },
    HasGone(TabId),
    CameIn(Box<Moved>),
    IsHidden(bool),
}

impl News {
    pub fn pane(&self) -> Option<PaneId> {
        match self {
            Self::Said { pane, .. } | Self::Ended(pane) => Some(*pane),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pressed {
    pub pane: PaneId,
    pub id: Option<String>,
    pub is_reported: bool,
    pub token: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Herald {
    news: Sender<News>,
    waker: Waker,
}

impl Herald {
    pub fn to(waker: Waker) -> (Self, Receiver<News>) {
        let (news, heard) = channel();

        (Self { news, waker }, heard)
    }

    pub fn tell(&self, news: News) {
        if self.news.send(news).is_ok() {
            self.waker.wake();
        }
    }
}
