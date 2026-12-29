use std::sync::mpsc::{Receiver, Sender, channel};

use vibeterm_ui::TabId;
use vibeterm_vt::Event;
use vibeterm_wayland::Waker;

use crate::{error::Error, loaded::Loaded};

#[derive(Debug)]
pub enum News {
    Said { tab: TabId, event: Event },
    Ended(TabId),
    Saved(Box<Loaded>),
    IsDark(bool),
    IsStill(bool),
    Pressed(Pressed),
    IsOpaque,
    CannotDraw(Error),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pressed {
    pub tab: TabId,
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
