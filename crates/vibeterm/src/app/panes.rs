use std::path::PathBuf;

use vibeterm_pty::{Program, is_sandboxed};
use vibeterm_ui::{
    Hearing, Landing, Pane, PaneId, PanePart, Panes, Parted, Rect, Side, Split, Tab, TabId,
    in_cards, who_hears,
};

use super::{App, Moved, NAME, OpenKind, carrying::Grip, pointer::Pull};
use crate::{error::Result as AppResult, folders::KnownFolder, remote::Connection};

const A_NUDGE: f32 = 0.04;
const MOVES_AFTER: f32 = 4.0;
const LEAVES_AFTER: f32 = 28.0;

pub(super) struct Landed {
    pub parted: Parted,
    pub at: Rect,
}

impl App {
    pub(super) fn focused_pane(&self) -> PaneId {
        self.tabs.focused().focused()
    }

    pub(super) fn split(&mut self, side: Side) {
        let program = self.usual_program();

        self.split_with(&program, None, side);
    }

    pub(super) fn split_with(
        &mut self,
        program: &Program,
        connection: Option<Connection>,
        side: Side,
    ) {
        let beside = self.focused_pane();

        if !self.layout.has_room_beside(beside, side, &self.measure) {
            self.say_briefly("There is no room for another pane");
            return;
        }

        self.request_open(OpenKind::Split {
            program: program.clone(),
            connection,
            side,
        });
    }

    pub(super) fn split_now(
        &mut self,
        program: &Program,
        connection: Option<Connection>,
        side: Side,
        folder: Option<PathBuf>,
    ) {
        let beside = self.focused_pane();

        if !self.layout.has_room_beside(beside, side, &self.measure) {
            self.say_briefly("There is no room for another pane");
            return;
        }

        if let Err(error) = self.split_now_result(program, connection, side, folder) {
            self.say_what_failed(&error);
        }
    }

    pub(super) fn split_now_result(
        &mut self,
        program: &Program,
        connection: Option<Connection>,
        side: Side,
        folder: Option<PathBuf>,
    ) -> AppResult<(TabId, PaneId)> {
        let beside = self.focused_pane();
        let before = self.tabs.focused().clone();
        let tab = Tab::of(Pane::new(NAME.to_owned()));
        let pane = tab.focused();

        self.tabs.focused_mut().join(tab, beside, side);
        self.lay_out();

        match self.started(pane, program, folder.clone()) {
            Ok(shell) => {
                if connection.is_none()
                    && let Some(path) = folder.as_ref()
                    && !is_sandboxed()
                {
                    shell.set_known_folder(KnownFolder {
                        folder: Some(path.clone()),
                        here: Some(path.clone()),
                    });
                }

                self.keep_connected(pane, shell, connection, folder);
                self.after_a_change_of_tab();
                Ok((self.tabs.focused().id, pane))
            }

            Err(error) => {
                *self.tabs.focused_mut() = before;
                Err(error)
            }
        }
    }

    pub(super) fn focus_pane(&mut self, pane: PaneId) {
        let Some(tab) = self.tabs.tab_of(pane) else {
            return;
        };
        let is_there = self.tabs.focused().id == tab && self.focused_pane() == pane;

        self.tabs.focus(tab);
        self.tabs.focused_mut().focus(pane);

        if !is_there {
            self.after_a_change_of_tab();
        }
    }

    pub(super) fn focus_what_is_under(&mut self, x: f64, y: f64) {
        if let Some(pane) = self.pane_uncovered_at(x, y) {
            self.focus_pane(pane);
        }
    }

    pub(super) fn show_where_it_drops(&mut self, at: Option<(f64, f64)>) {
        let drops_on = at.and_then(|(x, y)| self.pane_uncovered_at(x, y));

        if self.drops_on != drops_on {
            self.drops_on = drops_on;
            self.is_stale = true;
        }
    }

    fn pane_uncovered_at(&self, x: f64, y: f64) -> Option<PaneId> {
        let (x, y) = self.extent.within(x, y);
        let is_covered = self.panel.is_some()
            || self.question.is_some()
            || self.palette.is_some()
            || self.menu.is_some();

        self.layout.pane_at(x, y).filter(|_| !is_covered)
    }

    pub(super) fn focus_the_pane(&mut self, side: Side) {
        let area = self.layout.body;
        let parted = self.tabs.focused().split().laid_out(area, 1.0);

        if let Some(pane) = parted.beside(self.focused_pane(), side) {
            self.focus_pane(pane);
        }
    }

    pub(super) fn swap_the_pane(&mut self, side: Side) {
        if self.tabs.focused_mut().swap_beside(side, self.layout.body) {
            self.is_stale = true;
            self.is_urgent = true;
            self.record_dirty = true;
        }
    }

    pub(super) fn nudge_the_divider(&mut self, side: Side) {
        let pane = self.focused_pane();
        let split = self.tabs.focused().split();
        let dividers = in_cards(split, self.layout.body, self.layout.least, &self.measure).dividers;

        if self
            .tabs
            .focused_mut()
            .split_mut()
            .nudge(pane, side, A_NUDGE, &dividers)
        {
            self.is_stale = true;
            self.record_dirty = true;
        }
    }

    pub(super) fn even_the_panes_out(&mut self) {
        self.tabs.focused_mut().split_mut().even_out();
        self.is_stale = true;
        self.record_dirty = true;
    }

    pub(super) fn fill_the_tab(&mut self) {
        let tab = self.tabs.focused_mut();

        if tab.is_split() {
            tab.is_filled_by_one = !tab.is_filled_by_one;
            self.after_a_change_of_tab();
        }
    }

    pub(super) fn toggle_type_in_all(&mut self) {
        let tab = self.tabs.focused_mut();

        if !tab.is_split() {
            self.say_briefly("There is only one pane in this tab");
            return;
        }

        tab.types_in_all = !tab.types_in_all;

        let is_on = tab.types_in_all;

        if is_on && tab.is_filled_by_one {
            tab.is_filled_by_one = false;
            self.after_a_change_of_tab();
        }

        self.say_briefly(if is_on {
            "Typing in all panes"
        } else {
            "Typing in one pane"
        });
        self.is_stale = true;
        self.is_urgent = true;
    }

    pub(super) fn panes_that_hear_in(&self, tab: &Tab) -> Vec<PaneId> {
        let focused = tab.focused();
        let panes: Vec<Hearing> = tab
            .panes()
            .iter()
            .map(|pane| match self.open.get(&pane.id) {
                Some(open) => Hearing {
                    pane: pane.id,
                    is_focused: pane.id == focused,
                    hides_input: open.secret.is_some() || open.shell.hides_what_is_typed(),
                    is_lost: open.is_lost,
                    has_ended: open.shell.has_ended(),
                },

                None => Hearing {
                    pane: pane.id,
                    is_focused: pane.id == focused,
                    hides_input: false,
                    is_lost: false,
                    has_ended: true,
                },
            })
            .collect();

        who_hears(tab.types_in_all, tab.is_filled_by_one, &panes)
    }

    pub(super) fn panes_that_hear(&self) -> Vec<PaneId> {
        self.panes_that_hear_in(self.tabs.focused())
    }

    pub(super) fn give_the_pane_a_tab(&mut self, pane: PaneId, place: Option<usize>) -> bool {
        let Some(from) = self.tabs.tab_of(pane) else {
            return false;
        };
        let Some(tab) = self.tabs.tab_mut(from).and_then(|tab| tab.take_out(pane)) else {
            return false;
        };
        let place = place
            .or_else(|| self.tabs.place_of(from).map(|place| place + 1))
            .unwrap_or_default();
        let id = tab.id;

        self.tabs.insert(tab, place);
        self.tabs.focus(id);
        self.sync_tabs();
        self.after_a_change_of_tab();
        true
    }

    pub(super) fn part_of_a_pane_under(&self) -> Option<PanePart> {
        let (x, y) = (self.pointer.x, self.pointer.y);

        self.layout.bars.iter().find_map(|bar| bar.part_at(x, y))
    }

    pub(super) fn pull_the_pane(&mut self, pull: Pull) {
        let scale = self.measure.scale;
        let (x, y) = (self.pointer.x, self.pointer.y);

        let has_moved = (x - pull.pressed.0).hypot(y - pull.pressed.1) > MOVES_AFTER * scale;

        if !pull.is_pulled && !has_moved {
            return;
        }

        self.pointer.pull(Pull {
            is_pulled: true,
            ..pull
        });

        let window = self.layout.window;
        let chrome = self.layout.chrome.as_ref();

        let is_at_the_chrome = chrome.is_some_and(|chrome| chrome.whole.holds(x, y));
        let has_left = !window.inset(-LEAVES_AFTER * scale).holds(x, y);

        if is_at_the_chrome || has_left {
            let place = chrome.map(|chrome| chrome.place_for(self.tabs.focused().id, x));

            self.pull_it_as_a_tab(pull.pane, place);
            return;
        }

        self.landing = self.landing_at(x, y, Some(pull.pane));
        self.is_stale = true;
    }

    fn pull_it_as_a_tab(&mut self, pane: PaneId, place: Option<usize>) {
        self.landing = None;

        if !self.give_the_pane_a_tab(pane, place) {
            return;
        }

        self.lay_out();

        let tab = self.tabs.focused().id;
        let rect = self
            .layout
            .chrome
            .as_ref()
            .and_then(|chrome| chrome.tab_rect(tab))
            .unwrap_or_default();

        let grip = Grip {
            tab,
            pressed: (self.pointer.x, self.pointer.y),
            within: (rect.width / 2.0, rect.height / 2.0),
            is_pulled: true,
        };

        self.pointer.hold(grip);
        self.pull(grip);
    }

    pub(super) fn landing_at(&self, x: f32, y: f32, pulled: Option<PaneId>) -> Option<Landing> {
        let (pane, rect) = self
            .layout
            .parted
            .panes
            .iter()
            .copied()
            .find(|(_, rect)| rect.holds(x, y))?;

        if self.panel.is_some() || self.question.is_some() || pulled == Some(pane) {
            return None;
        }

        match Side::nearest(rect, x, y, &self.measure) {
            Some(side) => Some(Landing::Beside(pane, side)),
            None => pulled.map(|_| Landing::InPlaceOf(pane)),
        }
    }

    pub(super) fn land_the_pane(&mut self, pane: PaneId) {
        let Some(landing) = self.landing.take() else {
            return;
        };
        let tab = self.tabs.focused_mut();

        match landing {
            Landing::InPlaceOf(other) => tab.split_mut().swap(pane, other),
            Landing::Beside(other, side) => tab.move_beside(pane, other, side),
        }

        self.is_stale = true;
        self.is_urgent = true;
        self.record_dirty = true;
    }

    pub(super) fn land(&mut self, moved: Tab, landing: Landing) -> Result<(), Tab> {
        let (Landing::Beside(beside, _) | Landing::InPlaceOf(beside)) = landing;
        let side = match landing {
            Landing::Beside(_, side) => side,
            Landing::InPlaceOf(_) => Side::Right,
        };
        let into = self.tabs.tab_of(beside).filter(|tab| *tab != moved.id);

        match into.and_then(|tab| self.tabs.tab_mut(tab)) {
            Some(tab) => {
                tab.join(moved, beside, side);
                Ok(())
            }

            None => Err(moved),
        }
    }

    pub(super) fn put_back(&mut self, pane: Moved, tab: TabId, was: Split, left: &Split) {
        let Moved { tab: out, open, .. } = pane;
        let id = out.focused();

        match self.tabs.tab_mut(tab) {
            Some(tab) if tab.split() == left => tab.put_back(out, was),

            Some(tab) => {
                let beside = tab.focused();

                tab.join(out, beside, Side::Right);
            }

            None => self.tabs.insert(out, self.tabs.focused_place() + 1),
        }

        self.open.extend(open);
        self.focus_pane(id);
    }

    pub(super) fn as_if_landed(&self) -> Option<Landed> {
        let landing = self.landing?;
        let tab = self.tabs.focused();

        if tab.is_filled_by_one {
            return None;
        }

        let pulled = self.pointer.pulled_pane().map(|pull| pull.pane);
        let mut split = tab.split().clone();

        let lands = match landing {
            Landing::InPlaceOf(other) => {
                let pulled = pulled?;

                split.swap(pulled, other);
                pulled
            }

            Landing::Beside(other, side) => {
                let lands = match pulled {
                    Some(pulled) => {
                        split = split.without(pulled)?;
                        pulled
                    }

                    None => self.guest.as_ref()?.tab.focused(),
                };

                split.join(other, side, Split::One(lands));
                lands
            }
        };
        let parted = in_cards(&split, self.layout.body, self.layout.least, &self.measure);

        let (_, at) = *parted.panes.iter().find(|(pane, _)| *pane == lands)?;

        Some(Landed { parted, at })
    }

    pub(super) fn has_cards(&self) -> bool {
        self.panel.is_none() && (self.layout.has_cards() || self.as_if_landed().is_some())
    }

    pub(super) fn lands_on(&self) -> Option<Rect> {
        self.landing
            .or(self.drops_on.map(Landing::InPlaceOf))?
            .covers(&self.layout.parted.panes)
    }

    pub(super) fn panes_drawn(&self) -> Panes<'_> {
        Panes {
            tab: self.tabs.focused(),
            bars: &self.layout.bars,
            dividers: &self.layout.parted.dividers,
            pointed: self.pointer.over_a_pane,
            pulled: self.pointer.divider(),
            is_active: self.is_focused,
            hearing: &self.drawn_hearing,
            tells_hosts: self.dress.config.window.host_colours,
            tells_progress: self.dress.config.terminal.progress_bar,
        }
    }
}
