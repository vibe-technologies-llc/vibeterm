use std::{
    collections::HashMap,
    ffi::OsString,
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{Arc, Once, Weak},
    thread,
};

use parking_lot::{Condvar, Mutex};
use vibeterm_core::GridSize;
use vibeterm_font::Fonts;
use vibeterm_pty::Program;
use vibeterm_ui::{PaneId, Tab};
use vibeterm_wayland::{Hung, Wire};

use crate::{
    app::{self, Moved},
    beginning::Making,
    crew,
    desktop::Desktop,
    error::{Error, Result},
    joining,
    loaded::in_a_line,
    news::{Herald, News},
    places::Places,
    record::{Recorder, SavedWindow},
    stage::Stage,
    watching,
};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct WindowId(u64);

#[cfg(test)]
impl WindowId {
    pub fn from_raw(id: u64) -> Self {
        Self(id)
    }
}

pub type Environment = Arc<[(OsString, OsString)]>;

#[derive(Default)]
pub struct Opening {
    pub program: Option<Program>,
    pub folder: Option<PathBuf>,
    pub environment: Option<Environment>,
    pub token: Option<String>,
    pub app_id: Option<String>,
    pub title: Option<String>,
    pub cells: Option<GridSize>,
    pub moved: Option<Box<Moved>>,
    pub size: Option<(u32, u32)>,
    pub hung: Option<Hung>,
    pub waited_for_by: Option<UnixStream>,
    pub is_measuring: bool,
    pub making: Option<Making>,
    pub restored: Option<SavedWindow>,
}

#[derive(Clone)]
pub struct Address {
    pub herald: Herald,
    pub stage: Arc<Stage>,
}

#[derive(Clone, Debug)]
pub struct Dragging {
    pub tab: Tab,
    pub holder: WindowId,
}

#[derive(Default)]
struct Room {
    is_left: bool,
    address: Option<Address>,
    waiting: Vec<News>,
}

#[derive(Default)]
struct Kept {
    rooms: HashMap<WindowId, Room>,
    homes: HashMap<PaneId, WindowId>,
    dragging: Option<Dragging>,
    next: u64,
    is_dark: Option<bool>,
    is_still: Option<bool>,
    is_shut: bool,
    failure: Option<Error>,
}

pub struct House {
    pub wire: Wire,
    pub fonts: Arc<Fonts>,
    pub places: Places,
    pub desktop: Desktop,
    recorder: Option<Recorder>,
    kept: Mutex<Kept>,
    emptied: Condvar,
    has_learned: Once,
}

impl House {
    pub fn built(
        wire: Wire,
        fonts: Arc<Fonts>,
        places: Places,
        recorder: Option<Recorder>,
    ) -> Arc<Self> {
        let house = Arc::new_cyclic(|house: &Weak<Self>| {
            let house = Weak::clone(house);

            Self {
                desktop: Desktop::reached(move |news| {
                    if let Some(house) = house.upgrade() {
                        house.hear_the_desktop(news);
                    }
                }),
                wire,
                fonts,
                places,
                recorder,
                kept: Mutex::default(),
                emptied: Condvar::new(),
                has_learned: Once::new(),
            }
        });
        let told = Arc::clone(&house);

        watching::tell_of_changes(house.places.clone(), move |loaded| {
            if let Some(config) = &loaded.config {
                told.set_restore(config.window.restore);
            }

            told.tell_everyone(|| News::Saved(Box::new(loaded.clone())));
        });
        house
    }

    pub fn is_recording(&self) -> bool {
        self.recorder.is_some()
    }

    pub fn set_restore(&self, enabled: bool) {
        if let Some(recorder) = &self.recorder {
            recorder.set_enabled(enabled);
        }
    }

    pub fn record_window(&self, id: WindowId, window: SavedWindow) {
        if let Some(recorder) = &self.recorder {
            recorder.update(id, window);
        }
    }

    pub fn close_recorded(&self, id: WindowId, final_window: Option<SavedWindow>) {
        if let Some(recorder) = &self.recorder {
            recorder.close(id, final_window);
        }
    }

    pub fn open(self: &Arc<Self>, opening: Opening) -> Option<WindowId> {
        let id = {
            let mut kept = self.kept.lock();

            if kept.is_shut {
                return None;
            }

            let id = WindowId(kept.next);

            kept.next += 1;
            kept.rooms.insert(id, Room::default());

            if let Some(moved) = &opening.moved {
                kept.settle(&moved.tab, id);
            }

            id
        };
        let house = Arc::clone(self);

        crew::set_to(move || {
            let waiting = opening
                .waited_for_by
                .as_ref()
                .and_then(|stream| stream.try_clone().ok());
            let ended = app::run(&house, id, opening);

            if let (Some(mut stream), Err(error)) = (waiting, &ended) {
                joining::tell_why_it_ended(&mut stream, error);
            }

            house.close(id, ended);
        });

        Some(id)
    }

    fn close(&self, id: WindowId, ended: Result<()>) {
        let mut kept = self.kept.lock();

        kept.rooms.remove(&id);
        kept.homes.retain(|_, home| *home != id);

        if let Err(error) = ended {
            if kept.rooms.is_empty() {
                kept.failure = Some(error);
            } else {
                tracing::error!("a window ended: {}", in_a_line(&error));
            }
        }

        if kept.rooms.is_empty() {
            kept.is_shut = true;
            self.emptied.notify_all();
        }
    }

    pub fn wait_until_empty(&self) -> Result<()> {
        let mut kept = self.kept.lock();

        while !kept.is_shut {
            self.emptied.wait(&mut kept);
        }

        let failure = kept.failure.take();

        drop(kept);

        if let Some(recorder) = &self.recorder {
            recorder.finish();
        }

        failure.map_or(Ok(()), Err)
    }

    pub fn is_the_last(&self, id: WindowId) -> bool {
        self.kept.lock().rooms.keys().all(|open| *open == id)
    }

    pub fn move_in(&self, id: WindowId, address: Address) {
        let mut kept = self.kept.lock();

        let known = [
            kept.is_dark.map(News::IsDark),
            kept.is_still.map(News::IsStill),
        ];

        if let Some(room) = kept.rooms.get_mut(&id) {
            let waiting = std::mem::take(&mut room.waiting);

            for news in known.into_iter().flatten().chain(waiting) {
                address.herald.tell(news);
            }

            room.address = Some(address);
        }
    }

    pub fn move_out(&self, id: WindowId) {
        if let Some(room) = self.kept.lock().rooms.get_mut(&id) {
            room.is_left = true;
        }
    }

    pub fn hand_over(
        &self,
        moved: Box<Moved>,
        to: WindowId,
        its: Vec<News>,
    ) -> Option<(Box<Moved>, Vec<News>)> {
        self.kept.lock().hand_over(moved, to, its)
    }

    pub fn address_of(&self, id: WindowId) -> Option<Address> {
        let kept = self.kept.lock();

        kept.rooms
            .get(&id)
            .filter(|room| !room.is_left)?
            .address
            .clone()
    }

    pub fn has_come_home(&self, pane: PaneId, id: WindowId) {
        self.kept.lock().homes.insert(pane, id);
    }

    pub fn has_gone(&self, pane: PaneId) {
        self.kept.lock().homes.remove(&pane);
    }

    pub fn pass_on(&self, from: WindowId, pane: PaneId, news: News) {
        let mut kept = self.kept.lock();

        let home = kept.homes.get(&pane).copied().filter(|home| *home != from);

        if let Some(room) = home.and_then(|home| kept.rooms.get_mut(&home)) {
            room.tell(news);
        }
    }

    pub fn tell(&self, id: WindowId, news: News) -> bool {
        let mut kept = self.kept.lock();

        let room = kept.rooms.get_mut(&id).filter(|room| !room.is_left);

        room.is_some_and(|room| {
            room.tell(news);
            true
        })
    }

    fn tell_everyone(&self, news: impl Fn() -> News) {
        for room in self.kept.lock().rooms.values_mut() {
            room.tell(news());
        }
    }

    fn hear_the_desktop(&self, news: News) {
        match news {
            News::IsDark(is_dark) => {
                self.kept.lock().is_dark = Some(is_dark);
                self.tell_everyone(|| News::IsDark(is_dark));
            }

            News::IsStill(is_still) => {
                self.kept.lock().is_still = Some(is_still);
                self.tell_everyone(|| News::IsStill(is_still));
            }

            News::Pressed(pressed) => {
                let home = self.kept.lock().homes.get(&pressed.pane).copied();

                if let Some(home) = home {
                    self.tell(home, News::Pressed(pressed));
                }
            }

            News::NoticeClosed(closed) => {
                let home = self.kept.lock().homes.get(&closed.pane).copied();

                if let Some(home) = home {
                    self.tell(home, News::NoticeClosed(closed));
                }
            }

            _ => {}
        }
    }

    pub fn learn_the_fonts(&self) {
        self.has_learned.call_once(|| {
            let fonts = Arc::clone(&self.fonts);

            thread::spawn(move || fonts.learn_what_each_covers());
        });
    }

    pub fn drag(&self, dragging: Option<Dragging>) {
        self.kept.lock().dragging = dragging;
    }

    pub fn dragged(&self) -> Option<Dragging> {
        self.kept.lock().dragging.clone()
    }
}

impl Kept {
    fn hand_over(
        &mut self,
        moved: Box<Moved>,
        to: WindowId,
        its: Vec<News>,
    ) -> Option<(Box<Moved>, Vec<News>)> {
        let tab = moved.tab.clone();

        let Some(room) = self.rooms.get_mut(&to).filter(|room| !room.is_left) else {
            return Some((moved, its));
        };

        room.tell(News::CameIn(moved));

        for news in its {
            room.tell(news);
        }

        self.settle(&tab, to);
        None
    }

    fn settle(&mut self, tab: &Tab, home: WindowId) {
        for pane in tab.panes() {
            self.homes.insert(pane.id, home);
        }
    }
}

impl Room {
    fn tell(&mut self, news: News) {
        match &self.address {
            Some(address) => address.herald.tell(news),
            None => self.waiting.push(news),
        }
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_ui::{Pane, Tab};

    use super::{Kept, Room, WindowId};
    use crate::{app::Moved, news::News};

    #[test]
    fn a_refused_hand_over_gives_back_the_moved_tab_and_its_news_in_order() {
        let to = WindowId::from_raw(1);
        let tab = Tab::of(Pane::new("shell".to_owned()));
        let pane = tab.focused();
        let moved = Box::new(Moved::empty(tab.clone()));
        let its = vec![
            News::HidesInput(pane),
            News::Ended {
                pane,
                code: Some(0),
            },
        ];

        let mut kept = Kept::default();

        kept.rooms.insert(
            to,
            Room {
                is_left: true,
                ..Room::default()
            },
        );

        let (returned, returned_news) = kept.hand_over(moved, to, its).unwrap();

        assert_eq!(returned.tab.id, tab.id);
        assert_eq!(returned_news.len(), 2);
        assert!(matches!(returned_news[0], News::HidesInput(id) if id == pane));
        assert!(matches!(
            returned_news[1],
            News::Ended {
                pane: id,
                code: Some(0),
            } if id == pane
        ));
        assert!(kept.rooms[&to].waiting.is_empty());
        assert!(!kept.homes.contains_key(&pane));
    }

    #[test]
    fn an_accepted_hand_over_delivers_the_tab_then_its_news_in_order() {
        let to = WindowId::from_raw(2);
        let tab = Tab::of(Pane::new("shell".to_owned()));
        let pane = tab.focused();
        let moved = Box::new(Moved::empty(tab.clone()));
        let its = vec![
            News::HidesInput(pane),
            News::Ended {
                pane,
                code: Some(7),
            },
        ];

        let mut kept = Kept::default();

        kept.rooms.insert(to, Room::default());

        assert!(kept.hand_over(moved, to, its).is_none());
        assert_eq!(kept.homes.get(&pane), Some(&to));

        let waiting = &kept.rooms[&to].waiting;

        assert_eq!(waiting.len(), 3);
        assert!(matches!(&waiting[0], News::CameIn(came) if came.tab.id == tab.id));
        assert!(matches!(waiting[1], News::HidesInput(id) if id == pane));
        assert!(matches!(
            waiting[2],
            News::Ended {
                pane: id,
                code: Some(7),
            } if id == pane
        ));
    }
}
