use std::{fmt, sync::Arc};

use vibeterm_config::Config;
use vibeterm_ui::{Closed, Landing, PaneId, Rect, Tab, TabId, Tabs};
use vibeterm_wayland::{Carried, Dragged, Hung, States};

use super::{App, Open};
use crate::{
    house::{Dragging, Opening, WindowId},
    layout::{Extent, Layout},
    news::News,
    shell::Shell,
};

const TEARS_AFTER: f32 = 28.0;
const MOVES_AFTER: f32 = 4.0;

pub struct Moved {
    pub tab: Tab,
    pub(super) open: Vec<(PaneId, Open)>,
    pub(super) zoom: f32,
    pub(super) set_by: Box<Config>,
}

#[cfg(test)]
impl Moved {
    pub(crate) fn empty(tab: Tab) -> Self {
        Self {
            tab,
            open: Vec::new(),
            zoom: 1.0,
            set_by: Box::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Grip {
    pub tab: TabId,
    pub pressed: (f32, f32),
    pub within: (f32, f32),
    pub is_pulled: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Carrying {
    tab: TabId,
    asked_for_by: Option<WindowId>,
    opens_when_let_go: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct WayOut {
    is_on_it: bool,
}

impl WayOut {
    fn begin(&mut self) {
        self.is_on_it = true;
    }

    fn end(&mut self) {
        self.is_on_it = false;
    }

    fn offers(&mut self, landing: Option<Landing>) -> Option<Landing> {
        if landing.is_none() {
            self.end();
        }

        landing.filter(|_| !self.is_on_it)
    }
}

impl Carrying {
    fn of(tab: TabId) -> Self {
        Self {
            tab,
            asked_for_by: None,
            opens_when_let_go: false,
        }
    }
}

impl fmt::Debug for Moved {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Moved")
            .field("tab", &self.tab)
            .finish_non_exhaustive()
    }
}

impl App {
    pub(super) fn grip_on(&self, tab: TabId) -> Grip {
        let pressed = (self.pointer.x, self.pointer.y);
        let rect = self.rect_of(tab).unwrap_or_default();

        Grip {
            tab,
            pressed,
            within: (pressed.0 - rect.x, pressed.1 - rect.y),
            is_pulled: false,
        }
    }

    fn rect_of(&self, tab: TabId) -> Option<Rect> {
        self.layout.chrome.as_ref()?.tab_rect(tab)
    }

    pub(super) fn pull(&mut self, grip: Grip) {
        let scale = self.measure.scale;
        let (x, y) = (self.pointer.x, self.pointer.y);

        if self.carrying.is_some() {
            return;
        }

        let has_moved = (x - grip.pressed.0).hypot(y - grip.pressed.1) > MOVES_AFTER * scale;

        if !grip.is_pulled && !has_moved {
            return;
        }

        if self.tabs.open().len() == 1 {
            self.carry_the_window(grip);
            return;
        }

        let is_torn = self
            .layout
            .chrome
            .as_ref()
            .is_some_and(|chrome| distance(chrome.whole, x, y) > TEARS_AFTER * scale);

        if is_torn {
            self.tear_out(grip);
        } else {
            self.pointer.hold(Grip {
                is_pulled: true,
                ..grip
            });
            self.move_under(grip.tab, x);
        }
    }

    fn move_under(&mut self, tab: TabId, x: f32) {
        if let Some(chrome) = &self.layout.chrome {
            self.tabs.move_to(tab, chrome.place_for(tab, x));
            self.is_stale = true;
            self.record_dirty = true;
        }
    }

    pub(super) fn hold_what_is_pulled(&mut self) {
        let guest = self
            .guest
            .as_ref()
            .and_then(|guest| Some((guest.tab.id, self.guest_at?)));

        let held = match self.pointer.pulled() {
            Some(grip) => Some((grip.tab, self.pointer.x - grip.within.0)),

            None => guest.and_then(|(tab, (x, _))| {
                let rect = self.rect_of(tab)?;

                Some((tab, x - rect.width / 2.0))
            }),
        };

        if let Some((chrome, (tab, left))) = self.layout.chrome.as_mut().zip(held) {
            chrome.hold(tab, left);
        }
    }

    fn carry_the_window(&mut self, grip: Grip) {
        self.pointer.forget();

        if !self.window.can_carry_windows() || !self.extent.is_floating() {
            self.window.start_moving();
            return;
        }

        let at = self.in_the_window(grip.pressed.0, grip.pressed.1);

        self.window.carry_a_tab(Some(at));
        self.is_carrying(grip.tab, false);
    }

    fn tear_out(&mut self, grip: Grip) {
        let at = self.where_it_hangs(grip);

        self.pointer.forget();
        self.way_out.begin();

        let carrier = self.window.carry_a_tab(None);

        if !carrier.moves_windows() {
            self.is_carrying(grip.tab, true);
            self.look_at_another_than(grip.tab);
            return;
        }

        let Some(moved) = self.take_out(grip.tab) else {
            return;
        };
        let tab = moved.tab.clone();
        let holder = self.open_beside(Box::new(moved), Some(Hung { from: carrier, at }));

        if let Some(holder) = holder {
            self.carrying = Some(Carrying::of(tab.id));
            self.house.drag(Some(Dragging { tab, holder }));
        }
    }

    fn look_at_another_than(&mut self, tab: TabId) {
        if self.tabs.focused().id == tab {
            self.focus_beside(self.tabs.focused_place() == 0);
        }
    }

    fn is_carrying(&mut self, tab: TabId, opens_when_let_go: bool) {
        let Some(open) = self.tabs.open().iter().find(|open| open.id == tab) else {
            return;
        };

        self.house.drag(Some(Dragging {
            tab: open.clone(),
            holder: self.id,
        }));
        self.carrying = Some(Carrying {
            opens_when_let_go,
            ..Carrying::of(tab)
        });
    }

    pub(super) fn open_beside(&self, moved: Box<Moved>, hung: Option<Hung>) -> Option<WindowId> {
        self.house.open(Opening {
            environment: self.environment.clone(),
            size: Some(self.floating),
            moved: Some(moved),
            hung,
            ..Opening::default()
        })
    }

    fn where_it_hangs(&self, grip: Grip) -> (i32, i32) {
        let Some(tab) = self.tabs.open().iter().find(|tab| tab.id == grip.tab) else {
            return (0, 0);
        };

        let extent = Extent {
            width: self.floating.0,
            height: self.floating.1,
            states: States::default(),
            ..self.extent
        };
        let alone = Layout::of(
            &extent,
            &Tabs::with(tab.clone()),
            &self.measure,
            self.cell,
            &self.dress.arranged(false),
            extent.chrome_look(),
        );
        let rect = alone
            .chrome
            .and_then(|chrome| chrome.tab_rect(grip.tab))
            .unwrap_or(alone.band);

        self.in_the_window(
            rect.x + grip.within.0.clamp(0.0, rect.width),
            rect.y + grip.within.1.clamp(0.0, rect.height),
        )
    }

    fn in_the_window(&self, x: f32, y: f32) -> (i32, i32) {
        let factor = self.extent.factor();

        ((x / factor).round() as i32, (y / factor).round() as i32)
    }

    pub(super) fn take_out(&mut self, tab: TabId) -> Option<Moved> {
        if self.tabs.open().len() == 1 {
            self.record_window();
        }

        let is_seen = self.tabs.focused().id == tab;
        let taken = self.tabs.tab(tab)?.clone();
        let panes: Vec<PaneId> = taken.panes().iter().map(|pane| pane.id).collect();

        self.take_leave_of(&panes);

        let open: Vec<(PaneId, Open)> = taken
            .panes()
            .iter()
            .filter_map(|pane| self.open.remove_entry(&pane.id))
            .collect();

        if open.is_empty() {
            return None;
        }

        let moved = Moved {
            tab: taken,
            open,
            zoom: self.dress.zoom,
            set_by: Box::new(self.dress.config.clone()),
        };

        for (pane, _) in &moved.open {
            self.forget_the_question_about(*pane);
        }

        self.forget_the_tab(tab, is_seen);
        Some(moved)
    }

    fn take_leave_of(&mut self, panes: &[PaneId]) {
        self.leave_the_search();
        self.release_held_buttons_in(panes);

        let told = self.told_the_focus.filter(|pane| panes.contains(pane));

        if let Some(open) = told.and_then(|pane| self.open.get(&pane)) {
            open.shell.tell_focus(false);
            self.told_the_focus = None;
        }
    }

    pub(super) fn take_pane_out(&mut self, pane: PaneId) -> Option<Moved> {
        let tab = self.tabs.tab_of(pane)?;
        let is_seen = self.tabs.focused().id == tab;
        let had_the_keys = self.focused_pane() == pane;

        self.take_leave_of(&[pane]);

        let moved = Moved {
            tab: self.tabs.tab_mut(tab)?.take_out(pane)?,
            open: vec![self.open.remove_entry(&pane)?],
            zoom: self.dress.zoom,
            set_by: Box::new(self.dress.config.clone()),
        };

        self.forget_the_question_about(pane);
        self.is_stale = true;
        self.record_dirty = true;

        if is_seen && had_the_keys {
            self.after_a_change_of_tab();
        }

        Some(moved)
    }

    pub(super) fn take_carried(&mut self, carried: Carried) {
        match carried {
            Carried::Taken => {
                if let Some(carrying) = &mut self.carrying {
                    carrying.opens_when_let_go = false;
                }
            }

            Carried::Over => {
                let Some(carrying) = self.carrying.take() else {
                    return;
                };

                self.house.drag(None);
                self.way_out.end();

                if let Some(to) = carrying.asked_for_by {
                    self.hand_over(carrying.tab, to);
                } else if carrying.opens_when_let_go
                    && self.tabs.open().len() > 1
                    && let Some(moved) = self.take_out(carrying.tab)
                {
                    self.open_beside(Box::new(moved), None);
                }
            }
        }
    }

    pub(super) fn take_dragged(&mut self, dragged: Dragged) {
        match dragged {
            Dragged::Over { x, y } => self.look_at_what_is_dragged(x, y),

            Dragged::Left => {
                self.way_out.end();
                self.send_the_guest_away();
            }

            Dragged::Dropped => {
                self.landed = self.landing.take();
                self.is_stale = true;

                let Some(guest) = &self.guest else {
                    return;
                };

                let is_asked_for = self.house.tell(
                    guest.holder,
                    News::HandOver {
                        tab: guest.tab.id,
                        to: self.id,
                    },
                );

                if !is_asked_for {
                    self.send_the_guest_away();
                }
            }
        }
    }

    fn look_at_what_is_dragged(&mut self, x: f64, y: f64) {
        let (x, y) = self.extent.within(x, y);

        let is_at_the_chrome = self.question.is_none() && self.layout.is_held_over_the_strip(x, y);

        let dragging = self
            .house
            .dragged()
            .filter(|dragging| dragging.holder != self.id || self.tabs.open().len() > 1);
        let landing = if is_at_the_chrome {
            None
        } else {
            self.way_out
                .offers(self.landing_at(x, y, None))
                .filter(|_| dragging.is_some() && !self.is_dragging_what_is_shown())
        };

        if let (Some(dragging), Some(landing)) = (&dragging, landing) {
            self.window.accept_the_drag(true);
            self.offer_a_landing(dragging.clone(), landing);
            return;
        }

        self.landing = None;

        let Some(dragging) = dragging.filter(|_| is_at_the_chrome) else {
            self.window.accept_the_drag(self.window.can_carry_windows());
            self.send_the_guest_away();
            return;
        };
        let tab = dragging.tab.id;

        self.window.accept_the_drag(true);
        self.guest_at = Some((x, y));
        self.guest.take_if(|guest| guest.holder == self.id);

        if dragging.holder != self.id && self.tabs.tab(tab).is_none() {
            let place = self
                .layout
                .chrome
                .as_ref()
                .map_or(0, |chrome| chrome.place_for(tab, x));

            if self.guest.is_none() {
                self.house.tell(dragging.holder, News::IsHidden(true));
            }

            self.tabs.insert(dragging.tab.clone(), place);
            self.guest = Some(dragging);
            self.pointer.is_at_the_chrome = true;
            self.is_stale = true;
            self.lay_out();
        }

        self.move_under(tab, x);
        self.is_opened_by_a_drag(true);
    }

    fn is_dragging_what_is_shown(&self) -> bool {
        self.house
            .dragged()
            .is_some_and(|dragging| dragging.tab.id == self.tabs.focused().id)
    }

    fn offer_a_landing(&mut self, dragging: Dragging, landing: Landing) {
        let is_from_elsewhere = dragging.holder != self.id;

        if self.landing != Some(landing) {
            self.landing = Some(landing);
            self.is_stale = true;
        }

        self.is_opened_by_a_drag(false);
        self.guest_at = None;

        if !is_from_elsewhere {
            self.guest = Some(dragging);
            return;
        }

        if self.tabs.close(dragging.tab.id) != Closed::NotOpen {
            self.is_stale = true;
            self.lay_out();
        }

        if self.guest.is_none() {
            self.house.tell(dragging.holder, News::IsHidden(true));
            self.guest = Some(dragging);
        }
    }

    fn is_opened_by_a_drag(&mut self, is_open: bool) {
        self.pointer.is_at_the_chrome = is_open;
    }

    pub(super) fn send_the_guest_away(&mut self) {
        self.is_opened_by_a_drag(false);

        self.guest_at = None;
        self.is_stale |= self.landing.take().is_some();

        if let Some(guest) = self.guest.take().filter(|guest| guest.holder != self.id) {
            self.house.tell(guest.holder, News::IsHidden(false));
            self.tabs.close(guest.tab.id);
            self.is_stale = true;
            self.lay_out();
        }
    }

    pub(super) fn is_carried_whole(&self) -> bool {
        self.window.can_carry_windows() && self.tabs.open().len() == 1
    }

    pub(super) fn is_a_guest(&self, tab: TabId) -> bool {
        self.guest.as_ref().is_some_and(|guest| guest.tab.id == tab)
    }

    pub(super) fn is_asked_for(&mut self, tab: TabId, to: WindowId) {
        match &mut self.carrying {
            Some(carrying) if carrying.tab == tab => carrying.asked_for_by = Some(to),
            _ => self.hand_over(tab, to),
        }
    }

    fn hand_over(&mut self, tab: TabId, to: WindowId) {
        let Some(address) = self.house.address_of(to) else {
            return;
        };
        let Some(moved) = self.take_out(tab) else {
            self.house.tell(to, News::HasGone(tab));
            return;
        };

        self.is_hidden = false;

        let shells: Vec<Arc<Shell>> = moved
            .open
            .iter()
            .map(|(_, open)| Arc::clone(&open.shell))
            .collect();
        let panes = moved.tab.split().panes();
        let mut others = Vec::new();
        let mut refused = None;

        for pane in &panes {
            self.folders.forget(*pane);
        }

        Shell::move_together(&shells, &address, || {
            let (its, rest) = self
                .news
                .take_all()
                .into_iter()
                .partition(|news| news.pane().is_some_and(|pane| panes.contains(&pane)));

            others = rest;
            refused = self.house.hand_over(Box::new(moved), to, its);
        });

        if let Some((moved, its)) = refused {
            self.open_beside(moved, None);

            for news in its {
                self.hear(news);
            }
        }

        for news in others {
            self.hear(news);
        }
    }

    pub(super) fn welcome(&mut self, moved: Moved) {
        let Moved {
            tab, open, set_by, ..
        } = moved;
        let id = tab.id;

        let pane = tab.focused();

        self.guest = None;
        self.guest_at = None;

        let moved_panes: Vec<PaneId> = open.iter().map(|(pane, _)| *pane).collect();

        for (_, open) in &open {
            open.shell.wear(self.dress.colours());
        }

        self.set_the_terminals(open.iter().map(|(_, open)| &open.shell), &set_by);

        self.open.extend(open);

        for pane in moved_panes {
            self.ask_for_a_folder(pane);
        }

        let tab = match self.landed.take() {
            Some(landing) => self.land(tab, landing).err(),
            None => Some(tab),
        };

        if let Some(tab) = tab {
            match self.tabs.tab_mut(id) {
                Some(guest) => *guest = tab,
                None => self.tabs.insert(tab, self.tabs.focused_place() + 1),
            }
        }

        self.focus_pane(pane);
        self.after_a_change_of_tab();
        self.is_stale = true;
    }
}

fn distance(rect: Rect, x: f32, y: f32) -> f32 {
    let across = (rect.x - x).max(x - rect.right()).max(0.0);
    let down = (rect.y - y).max(y - rect.bottom()).max(0.0);

    across.hypot(down)
}

#[cfg(test)]
mod tests {
    use vibeterm_ui::{Landing, PaneId, Rect, Side};

    use super::{WayOut, distance};

    #[test]
    fn a_tab_on_its_way_out_splits_nothing_until_it_was_clear_of_the_edges() {
        let above = Some(Landing::Beside(PaneId::another(), Side::Above));
        let right = Some(Landing::Beside(PaneId::another(), Side::Right));

        let mut way_out = WayOut::default();

        assert_eq!(way_out.offers(above), above);

        way_out.begin();

        assert_eq!(way_out.offers(above), None);
        assert_eq!(way_out.offers(right), None);
        assert_eq!(way_out.offers(None), None);
        assert_eq!(way_out.offers(right), right);
        assert_eq!(way_out.offers(above), above);
    }

    #[test]
    fn a_tab_is_as_far_from_the_strip_as_its_nearest_edge() {
        let strip = Rect::new(10.0, 0.0, 100.0, 40.0);

        assert_eq!(distance(strip, 50.0, 20.0), 0.0);
        assert_eq!(distance(strip, 50.0, 70.0), 30.0);
        assert_eq!(distance(strip, 113.0, 44.0), 5.0);
        assert_eq!(distance(strip, 0.0, 20.0), 10.0);
    }
}
