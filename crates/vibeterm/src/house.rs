use std::{
    collections::HashMap,
    ffi::OsString,
    path::PathBuf,
    sync::{
        Arc, Once, Weak,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use parking_lot::{Condvar, Mutex};
use vibeterm_config::{Overrides, Settings, Start};
use vibeterm_core::GridSize;
use vibeterm_font::Fonts;
use vibeterm_pty::{PaneOrigin, Program};
use vibeterm_ui::{PaneId, Tab, TabId};
use vibeterm_wayland::{Hung, Wire};

use crate::{
    app::{self, Moved},
    beginning::Making,
    crew,
    desktop::Desktop,
    error::{Error, Result},
    joining::Waiter,
    loaded::in_a_line,
    news::{Herald, News},
    places::Places,
    record::{Recorder, SavedWindow},
    stage::Stage,
    telling::{Refusal, Target},
    watching,
};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct WindowId(u64);

impl WindowId {
    pub const fn raw(self) -> u64 {
        self.0
    }

    pub const fn from_raw(id: u64) -> Self {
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
    pub start: Option<Start>,
    pub options: Arc<Overrides>,
    pub moved: Option<Box<Moved>>,
    pub size: Option<(u32, u32)>,
    pub hung: Option<Hung>,
    pub waited_for_by: Option<Waiter>,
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

struct Kept {
    rooms: HashMap<WindowId, Room>,
    used_order: Vec<WindowId>,
    homes: HashMap<PaneId, WindowId>,
    tab_homes: HashMap<TabId, WindowId>,
    origins: HashMap<PaneId, PaneOrigin>,
    dragging: Option<Dragging>,
    next: u64,
    is_dark: Option<bool>,
    is_still: Option<bool>,
    is_read_aloud: Option<bool>,
    is_shut: bool,
    failure: Option<Error>,
}

impl Default for Kept {
    fn default() -> Self {
        Self {
            rooms: HashMap::new(),
            used_order: Vec::new(),
            homes: HashMap::new(),
            tab_homes: HashMap::new(),
            origins: HashMap::new(),
            dragging: None,
            next: 1,
            is_dark: None,
            is_still: None,
            is_read_aloud: None,
            is_shut: false,
            failure: None,
        }
    }
}

pub struct House {
    pub wire: Wire,
    pub fonts: Arc<Fonts>,
    pub places: Places,
    pub desktop: Desktop,
    recorder: Option<Recorder>,
    obeys_programs_inside: AtomicBool,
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
        let obeys = Settings::read(&places.config)
            .ok()
            .is_some_and(|settings| settings.config.terminal.obeys_programs_inside);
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
                obeys_programs_inside: AtomicBool::new(obeys),
                kept: Mutex::default(),
                emptied: Condvar::new(),
                has_learned: Once::new(),
            }
        });
        let told = Arc::clone(&house);

        watching::tell_of_changes(house.places.clone(), move |loaded| {
            if let Some(config) = &loaded.config {
                told.set_restore(config.window.restore);
                told.set_obeys_programs_inside(config.terminal.obeys_programs_inside);
            }

            told.tell_everyone(|| News::Saved(Box::new(loaded.clone())));
        });
        house
    }

    pub fn obeys_programs_inside(&self) -> bool {
        self.obeys_programs_inside.load(Ordering::Acquire)
    }

    pub fn set_obeys_programs_inside(&self, obeys: bool) {
        self.obeys_programs_inside.store(obeys, Ordering::Release);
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
            kept.touch_window(id);

            if let Some(moved) = &opening.moved {
                kept.settle(&moved.tab, id);
            }

            id
        };
        let house = Arc::clone(self);

        crew::set_to(move || {
            let waiting = opening.waited_for_by.clone();
            let ended = app::run(&house, id, opening);

            if let (Some(waiter), Err(error)) = (&waiting, &ended) {
                waiter.tell_why_it_ended(error);
            }

            house.close(id, ended);
        });

        Some(id)
    }

    fn close(&self, id: WindowId, ended: Result<()>) {
        let mut guard = self.kept.lock();

        let kept = &mut *guard;

        kept.rooms.remove(&id);
        kept.used_order.retain(|used| *used != id);
        kept.homes.retain(|_, home| *home != id);
        kept.tab_homes.retain(|_, home| *home != id);
        kept.origins.retain(|pane, _| kept.homes.contains_key(pane));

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
            kept.is_read_aloud.map(News::IsReadAloud),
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

    pub fn focused_window(&self, id: WindowId) {
        self.kept.lock().touch_window(id);
    }

    pub fn set_window_tabs(&self, id: WindowId, tabs: impl IntoIterator<Item = TabId>) {
        let mut kept = self.kept.lock();

        kept.tab_homes.retain(|_, home| *home != id);

        for tab in tabs {
            kept.tab_homes.insert(tab, id);
        }
    }

    pub fn open_windows(&self) -> Vec<WindowId> {
        self.kept
            .lock()
            .rooms
            .iter()
            .filter(|(_, room)| !room.is_left)
            .map(|(id, _)| *id)
            .collect()
    }

    pub fn window_for(&self, target: Target) -> std::result::Result<WindowId, Refusal> {
        self.kept.lock().window_for(target)
    }

    pub fn pane_origins(&self) -> Vec<PaneOrigin> {
        self.kept.lock().origins.values().cloned().collect()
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

    pub fn has_come_home(&self, pane: PaneId, id: WindowId, origin: PaneOrigin) {
        let mut kept = self.kept.lock();

        kept.homes.insert(pane, id);
        kept.origins.insert(pane, origin);
    }

    pub fn has_gone(&self, pane: PaneId) {
        let mut kept = self.kept.lock();

        kept.homes.remove(&pane);
        kept.origins.remove(&pane);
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

            News::IsReadAloud(is_read_aloud) => {
                self.kept.lock().is_read_aloud = Some(is_read_aloud);
                self.tell_everyone(|| News::IsReadAloud(is_read_aloud));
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
    fn touch_window(&mut self, id: WindowId) {
        if self.rooms.get(&id).is_some_and(|room| !room.is_left) {
            self.used_order.retain(|used| *used != id);
            self.used_order.push(id);
        }
    }

    fn window_for(&self, target: Target) -> std::result::Result<WindowId, Refusal> {
        let is_live = |id: WindowId| self.rooms.get(&id).is_some_and(|room| !room.is_left);

        match target {
            Target::Default => self
                .used_order
                .iter()
                .rev()
                .copied()
                .find(|id| is_live(*id))
                .ok_or(Refusal::NoWindowOpen),

            Target::Window(raw) => {
                let id = WindowId::from_raw(raw);

                is_live(id)
                    .then_some(id)
                    .ok_or(Refusal::NoSuchWindow { id: raw })
            }

            Target::Tab(raw) => self
                .tab_homes
                .get(&TabId::from_raw(raw))
                .copied()
                .filter(|id| is_live(*id))
                .ok_or(Refusal::NoSuchTab { id: raw }),

            Target::Pane(raw) => self
                .homes
                .get(&PaneId::from_raw(raw))
                .copied()
                .filter(|id| is_live(*id))
                .ok_or(Refusal::NoSuchPane { id: raw }),
        }
    }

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
        self.tab_homes.insert(tab.id, home);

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
    use crate::{
        app::Moved,
        news::News,
        telling::{Refusal, Target},
    };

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
        assert_eq!(kept.tab_homes.get(&tab.id), Some(&to));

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

    #[test]
    fn finding_a_target_follows_the_last_used_window_and_refuses_closed_or_unknown_ids() {
        let first = WindowId::from_raw(1);
        let second = WindowId::from_raw(2);
        let tab_one = Tab::of(Pane::new("one".to_owned()));
        let tab_two = Tab::of(Pane::new("two".to_owned()));
        let pane_one = tab_one.focused();
        let pane_two = tab_two.focused();

        let mut kept = Kept::default();

        assert_eq!(kept.window_for(Target::Default), Err(Refusal::NoWindowOpen));

        kept.rooms.insert(first, Room::default());
        kept.touch_window(first);
        kept.settle(&tab_one, first);

        kept.rooms.insert(second, Room::default());
        kept.touch_window(second);
        kept.settle(&tab_two, second);

        assert_eq!(kept.window_for(Target::Default), Ok(second));

        kept.touch_window(first);

        assert_eq!(kept.window_for(Target::Default), Ok(first));
        assert_eq!(kept.window_for(Target::Window(first.raw())), Ok(first));
        assert_eq!(kept.window_for(Target::Window(second.raw())), Ok(second));
        assert_eq!(kept.window_for(Target::Tab(tab_one.id.raw())), Ok(first));
        assert_eq!(kept.window_for(Target::Tab(tab_two.id.raw())), Ok(second));
        assert_eq!(kept.window_for(Target::Pane(pane_one.raw())), Ok(first));
        assert_eq!(kept.window_for(Target::Pane(pane_two.raw())), Ok(second));

        kept.rooms.get_mut(&first).unwrap().is_left = true;

        assert_eq!(kept.window_for(Target::Default), Ok(second));
        assert_eq!(
            kept.window_for(Target::Window(first.raw())),
            Err(Refusal::NoSuchWindow { id: first.raw() })
        );
        assert_eq!(
            kept.window_for(Target::Tab(tab_one.id.raw())),
            Err(Refusal::NoSuchTab {
                id: tab_one.id.raw()
            })
        );
        assert_eq!(
            kept.window_for(Target::Pane(pane_one.raw())),
            Err(Refusal::NoSuchPane { id: pane_one.raw() })
        );
        assert_eq!(
            kept.window_for(Target::Pane(999_999)),
            Err(Refusal::NoSuchPane { id: 999_999 })
        );
    }
}
