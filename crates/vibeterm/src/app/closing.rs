use std::time::{Duration, Instant};

use vibeterm_ui::{PaneId, Split, TabId};
use vibeterm_vt::Event as Said;

use super::{App, Moved, OpenKind};
use crate::{
    error::Error,
    news::{News, Queue},
};

const KEPT_FOR: Duration = Duration::from_secs(10);

enum From {
    ATab(usize),
    APane { tab: TabId, was: Split, left: Split },
}

pub(super) struct Shut {
    moved: Moved,
    from: From,
    news: Queue,
    until: Instant,
}

impl App {
    pub(super) fn shut_tab(&mut self, tab: TabId) {
        let Some(place) = self.tabs.place_of(tab) else {
            return;
        };
        let is_the_last = self.tabs.open().len() == 1;

        if let Some(moved) = self.take_out(tab) {
            if is_the_last {
                self.hang_up(&moved);
            } else {
                self.keep_a_while(moved, From::ATab(place));
            }
        }
    }

    pub(super) fn shut_pane(&mut self, pane: PaneId) {
        let Some(tab) = self.tabs.tab_of(pane) else {
            return;
        };

        if !self.tabs.tab(tab).is_some_and(|tab| tab.is_split()) {
            self.shut_tab(tab);
            return;
        }

        let split_of = |app: &Self| app.tabs.tab(tab).map(|tab| tab.split().clone());
        let was = split_of(self);
        let moved = self.take_pane_out(pane);
        let left = split_of(self);

        if let (Some(moved), Some(was), Some(left)) = (moved, was, left) {
            self.keep_a_while(moved, From::APane { tab, was, left });
        }
    }

    fn hang_up(&self, moved: &Moved) {
        for (pane, open) in &moved.open {
            open.hang_up();
            self.folders.forget(*pane);
            self.house.has_gone(*pane);
        }
    }

    fn keep_a_while(&mut self, moved: Moved, from: From) {
        let now = Instant::now();
        let until = now + KEPT_FOR;

        self.shut.push(Shut {
            moved,
            from,
            news: Queue::default(),
            until,
        });
        self.sync_tabs();
    }

    pub(super) fn bring_back(&mut self) {
        let Some(Shut {
            moved,
            from,
            mut news,
            ..
        }) = self.shut.pop()
        else {
            self.say_briefly("Nothing was closed just now");
            return;
        };

        for (_, open) in &moved.open {
            open.shell.wear(self.dress.colours());
        }

        match from {
            From::APane { tab, was, left } => self.put_back(moved, tab, was, &left),

            From::ATab(place) => {
                let Moved { tab, open, .. } = moved;
                let id = tab.id;

                self.tabs.insert(tab, place);
                self.open.extend(open);
                self.focus(id);
            }
        }

        for news in news.take_all() {
            match news {
                News::Said {
                    pane,
                    event: Said::Rang,
                } => self.call_for_a_look(pane),

                news => self.hear(news),
            }
        }

        self.sync_tabs();
        self.is_stale = true;
        self.record_dirty = true;
    }

    pub(super) fn is_shut(&self, pane: PaneId) -> bool {
        self.shut
            .iter()
            .any(|shut| shut.moved.tab.pane(pane).is_some())
    }

    pub(super) fn hear_of_what_is_shut(&mut self, pane: PaneId, news: News) {
        let Some(place) = self
            .shut
            .iter()
            .position(|shut| shut.moved.tab.pane(pane).is_some())
        else {
            return;
        };

        if !matches!(news, News::Ended { .. }) {
            self.shut[place].news.push(news);
            return;
        }

        self.house.has_gone(pane);

        let moved = &mut self.shut[place].moved;

        moved.open.retain(|(id, open)| {
            if *id == pane {
                open.hang_up();
            }

            *id != pane
        });

        if moved.tab.take_out(pane).is_none() {
            self.shut.remove(place);
        }
    }

    pub(super) fn first_to_go(&self) -> Option<Instant> {
        self.shut.iter().map(|shut| shut.until).min()
    }

    pub(super) fn let_go_of_what_is_shut(&mut self, now: Instant) {
        while self.shut.first().is_some_and(|shut| shut.until <= now) {
            let shut = self.shut.remove(0);

            self.hang_up(&shut.moved);
        }
    }

    pub(super) fn tell_why_it_ended(&self, error: &Error) {
        if let Some(waiter) = &self.waited_for_by {
            waiter.tell_why_it_ended(error);
        }

        let shut = self.shut.iter().flat_map(|shut| &shut.moved.open);

        for (_, open) in shut {
            if let Some(waiter) = &open.waited_for_by {
                waiter.tell_why_it_ended(error);
            }
        }

        for open in self.open.values() {
            if let Some(waiter) = &open.waited_for_by {
                waiter.tell_why_it_ended(error);
            }
        }
    }

    pub(super) fn hang_everything_up(&self) {
        let shut = self.shut.iter().flat_map(|shut| &shut.moved.open);

        for (_, open) in shut {
            open.hang_up();
        }

        for open in self.open.values() {
            open.hang_up();
        }

        for temp in &self.temp_files {
            temp.remove();
        }

        for awaited in &self.awaited_opens {
            if let OpenKind::Tab {
                temp_file: Some(temp),
                ..
            } = &awaited.kind
            {
                temp.remove();
            }
        }
    }
}
