use std::sync::atomic::{AtomicU64, Ordering};

use crate::{Host, Name, Rect, Side, Split};

const LONGEST_NAME: usize = 256;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct TabId(u64);

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct PaneId(u64);

impl TabId {
    pub fn another() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);

        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    pub const fn raw(self) -> u64 {
        self.0
    }

    pub const fn from_raw(id: u64) -> Self {
        Self(id)
    }
}

impl PaneId {
    pub fn another() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);

        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    pub const fn raw(self) -> u64 {
        self.0
    }

    pub const fn from_raw(id: u64) -> Self {
        Self(id)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Working {
    #[default]
    Not,
    Somewhat(u8),
    Going,
    Failed,
    Paused(u8),
    Waiting,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Called,
    Waits,
    Done,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Working,
    Running(u8),
    Waiting,
    Done,
    Failed,
    Called,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pane {
    pub id: PaneId,
    pub title: String,
    pub name: Name,
    pub host: Option<Host>,
    pub mark: Option<Mark>,
    pub working: Working,
}

impl State {
    const fn presses(self) -> u8 {
        match self {
            Self::Idle => 0,
            Self::Called => 1,
            Self::Done => 2,
            Self::Working => 3,
            Self::Running(_) => 4,
            Self::Failed => 5,
            Self::Waiting => 6,
        }
    }
}

impl Pane {
    pub fn state(&self) -> State {
        match (self.working, self.mark) {
            (Working::Waiting | Working::Paused(_), _) | (_, Some(Mark::Waits)) => State::Waiting,
            (Working::Failed, _) => State::Failed,
            (Working::Going, _) => State::Working,
            (Working::Somewhat(percent), _) => State::Running(percent),
            (Working::Not, Some(Mark::Done)) => State::Done,
            (Working::Not, Some(Mark::Failed)) => State::Failed,
            (Working::Not, Some(Mark::Called)) => State::Called,
            (Working::Not, None) => State::Idle,
        }
    }

    pub fn on_a_pill(&self) -> Option<State> {
        matches!(
            self.working,
            Working::Going | Working::Failed | Working::Waiting
        )
        .then(|| self.state())
    }

    pub fn new(title: String) -> Self {
        Self {
            id: PaneId::another(),
            name: Name::of(&title, "", ""),
            title,
            host: None,
            mark: None,
            working: Working::Not,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hearing {
    pub pane: PaneId,
    pub is_focused: bool,
    pub hides_input: bool,
    pub is_lost: bool,
    pub has_ended: bool,
}

pub fn who_hears(types_in_all: bool, is_filled_by_one: bool, panes: &[Hearing]) -> Vec<PaneId> {
    let can_hear = |pane: &Hearing| !pane.is_lost && !pane.has_ended;
    let focused = panes.iter().find(|pane| pane.is_focused);

    if !types_in_all || is_filled_by_one {
        return focused
            .filter(|pane| can_hear(pane))
            .map(|pane| pane.pane)
            .into_iter()
            .collect();
    }

    if let Some(focused) = focused.filter(|pane| can_hear(pane) && pane.hides_input) {
        return vec![focused.pane];
    }

    panes
        .iter()
        .filter(|pane| can_hear(pane) && !pane.hides_input)
        .map(|pane| pane.pane)
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: TabId,
    pub is_filled_by_one: bool,
    pub types_in_all: bool,
    panes: Vec<Pane>,
    split: Split,
    focused: PaneId,
    given: Option<Box<Name>>,
}

impl Tab {
    pub fn of(pane: Pane) -> Self {
        Self {
            id: TabId::another(),
            is_filled_by_one: false,
            types_in_all: false,
            split: Split::One(pane.id),
            focused: pane.id,
            panes: vec![pane],
            given: None,
        }
    }

    pub fn is_typing_in_all(&self) -> bool {
        self.types_in_all && self.is_split() && !self.is_filled_by_one
    }

    pub fn move_beside(&mut self, pane: PaneId, other: PaneId, side: Side) {
        let was_typing_in_all = self.types_in_all;

        if let Some(pulled) = self.take_out(pane) {
            self.join(pulled, other, side);
            self.types_in_all = was_typing_in_all;
        }
    }

    pub fn panes(&self) -> &[Pane] {
        &self.panes
    }

    pub fn pane(&self, id: PaneId) -> Option<&Pane> {
        self.panes.iter().find(|pane| pane.id == id)
    }

    pub fn pane_mut(&mut self, id: PaneId) -> Option<&mut Pane> {
        self.panes.iter_mut().find(|pane| pane.id == id)
    }

    pub fn split(&self) -> &Split {
        &self.split
    }

    pub fn split_mut(&mut self) -> &mut Split {
        &mut self.split
    }

    pub fn is_split(&self) -> bool {
        self.panes.len() > 1
    }

    pub fn is_shown(&self, pane: PaneId) -> bool {
        if self.is_filled_by_one {
            self.focused == pane
        } else {
            self.pane(pane).is_some()
        }
    }

    pub fn focused(&self) -> PaneId {
        self.focused
    }

    pub fn focus(&mut self, id: PaneId) -> bool {
        let is_here = self.pane(id).is_some();

        if is_here {
            self.focused = id;
        }

        is_here
    }

    pub fn swap_beside(&mut self, side: Side, within: Rect) -> bool {
        if self.is_filled_by_one {
            return false;
        }

        self.split.swap_beside(self.focused, side, within)
    }

    pub fn join(&mut self, other: Self, beside: PaneId, side: Side) {
        self.split.join(beside, side, other.split);
        self.panes.extend(other.panes);
        self.focused = other.focused;
        self.is_filled_by_one = false;
    }

    pub fn take_out(&mut self, id: PaneId) -> Option<Self> {
        if !self.is_split() {
            return None;
        }

        let place = self.panes.iter().position(|pane| pane.id == id)?;
        let left = self.split.clone().without(id)?;
        let pane = self.panes.remove(place);

        self.split = left;
        self.is_filled_by_one = false;

        if !self.is_split() {
            self.types_in_all = false;
        }

        if self.focused == id {
            self.focused = self.split.first();
        }

        Some(Self::of(pane))
    }

    pub fn put_back(&mut self, other: Self, as_it_was: Split) {
        self.panes.extend(other.panes);
        self.split = as_it_was;
        self.focused = other.focused;
        self.is_filled_by_one = false;
    }

    fn the_pane_that_has_the_keys(&self) -> &Pane {
        self.pane(self.focused).unwrap_or(&self.panes[0])
    }

    fn the_pane_that_presses_most(&self) -> &Pane {
        self.panes
            .iter()
            .fold(self.the_pane_that_has_the_keys(), |most, pane| {
                if pane.state().presses() > most.state().presses() {
                    pane
                } else {
                    most
                }
            })
    }

    pub fn title(&self) -> &str {
        self.given.as_ref().map_or_else(
            || self.the_pane_that_has_the_keys().title.as_str(),
            |name| name.whole.as_str(),
        )
    }

    pub fn name(&self) -> &Name {
        self.given
            .as_deref()
            .unwrap_or_else(|| &self.the_pane_that_has_the_keys().name)
    }

    pub fn host(&self) -> Option<&Host> {
        self.the_pane_that_has_the_keys().host.as_ref()
    }

    pub fn name_beside(&self, host: &Host) -> Name {
        match self.given.as_deref() {
            Some(given) => given.clone(),
            None => self.name().beside(host),
        }
    }

    pub fn rename(&mut self, name: &str) {
        self.given = clean_name(name);
    }

    pub fn given_name(&self) -> Option<&str> {
        self.given.as_ref().map(|name| name.whole.as_str())
    }

    pub fn state(&self) -> State {
        self.the_pane_that_presses_most().state()
    }

    pub fn is_told_on_a_pill(&self) -> bool {
        let pane = self.the_pane_that_presses_most();
        let is_on_screen = !self.is_filled_by_one || pane.id == self.focused;

        is_on_screen && pane.on_a_pill().is_some()
    }

    pub fn is_marked(&self) -> bool {
        self.panes.iter().any(|pane| pane.mark.is_some())
    }

    fn is_looked_at(&mut self) {
        for pane in &mut self.panes {
            pane.mark = pane.mark.filter(|mark| *mark == Mark::Waits);
        }
    }
}

fn clean_name(text: &str) -> Option<Box<Name>> {
    let cleaned: String = text
        .chars()
        .map(|letter| if letter == '\n' { ' ' } else { letter })
        .filter(|letter| !letter.is_control())
        .collect();
    let trimmed = cleaned.trim();

    if trimmed.is_empty() {
        return None;
    }

    let mut name = trimmed.to_owned();

    if name.len() > LONGEST_NAME {
        let end = name.floor_char_boundary(LONGEST_NAME);

        name.truncate(end);
        name = name.trim_end().to_owned();
    }

    (!name.is_empty()).then(|| {
        Box::new(Name {
            what: name.clone(),
            folder: None,
            whole: name,
        })
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    OneOfSeveral,
    TheLast,
    NotOpen,
}

#[derive(Clone, Debug)]
pub struct Tabs {
    open: Vec<Tab>,
    focused: usize,
    visited: Vec<TabId>,
}

impl Tabs {
    pub fn with_one(title: String) -> Self {
        Self::with(Tab::of(Pane::new(title)))
    }

    pub fn with(tab: Tab) -> Self {
        let id = tab.id;

        Self {
            open: vec![tab],
            focused: 0,
            visited: vec![id],
        }
    }

    fn note_focused(&mut self) {
        let id = self.focused().id;

        self.visited.retain(|seen| *seen != id);
        self.visited.push(id);
    }

    pub fn insert(&mut self, tab: Tab, place: usize) {
        let focused = self.focused().id;

        self.open.insert(place.min(self.open.len()), tab);
        self.focused = self.place_of(focused).unwrap_or(0);
    }

    pub fn open(&self) -> &[Tab] {
        &self.open
    }

    pub fn focused(&self) -> &Tab {
        &self.open[self.focused]
    }

    pub fn focused_mut(&mut self) -> &mut Tab {
        &mut self.open[self.focused]
    }

    pub fn open_beside_the_focused(&mut self, tab: Tab) -> TabId {
        let id = tab.id;

        self.focused += 1;
        self.open.insert(self.focused, tab);
        self.note_focused();

        id
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.open.iter_mut().find(|tab| tab.id == id)
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        self.open.iter().find(|tab| tab.id == id)
    }

    pub fn tab_of(&self, pane: PaneId) -> Option<TabId> {
        self.open
            .iter()
            .find(|tab| tab.pane(pane).is_some())
            .map(|tab| tab.id)
    }

    pub fn pane(&self, id: PaneId) -> Option<&Pane> {
        self.open.iter().find_map(|tab| tab.pane(id))
    }

    pub fn panes_mut(&mut self) -> impl Iterator<Item = &mut Pane> {
        self.open.iter_mut().flat_map(|tab| &mut tab.panes)
    }

    pub fn pane_mut(&mut self, id: PaneId) -> Option<&mut Pane> {
        self.open.iter_mut().find_map(|tab| tab.pane_mut(id))
    }

    pub fn focus(&mut self, id: TabId) -> bool {
        self.place_of(id).is_some_and(|place| self.focus_at(place))
    }

    pub fn focus_at(&mut self, place: usize) -> bool {
        let Some(tab) = self.open.get_mut(place) else {
            return false;
        };

        tab.is_looked_at();
        self.focused = place;
        self.note_focused();
        true
    }

    pub fn former(&self) -> Option<TabId> {
        let focused = self.focused().id;

        self.visited.iter().rev().copied().find(|id| *id != focused)
    }

    pub fn focus_the_former(&mut self) -> bool {
        self.former().is_some_and(|id| self.focus(id))
    }

    pub fn focus_the_next(&mut self) {
        self.focus_at((self.focused + 1) % self.open.len());
    }

    pub fn focus_the_previous(&mut self) {
        self.focus_at((self.focused + self.open.len() - 1) % self.open.len());
    }

    pub fn move_to(&mut self, id: TabId, place: usize) {
        let Some(from) = self.place_of(id) else {
            return;
        };

        let focused = self.focused().id;
        let tab = self.open.remove(from);

        self.open.insert(place.min(self.open.len()), tab);
        self.focused = self.place_of(focused).unwrap_or(0);
    }

    pub fn the_one_that_waits(&self) -> Option<TabId> {
        let after = self.focused + 1;

        self.open
            .iter()
            .cycle()
            .skip(after)
            .take(self.open.len() - 1)
            .find(|tab| tab.state() == State::Waiting)
            .map(|tab| tab.id)
    }

    pub fn the_pane_that_waits(&self) -> Option<PaneId> {
        let waiting = |tab: &Tab| {
            tab.panes
                .iter()
                .find(|pane| pane.state() == State::Waiting && pane.id != self.focused().focused)
                .map(|pane| pane.id)
        };

        waiting(self.focused()).or_else(|| waiting(self.tab(self.the_one_that_waits()?)?))
    }

    pub fn waiting(&self) -> usize {
        self.open
            .iter()
            .filter(|tab| tab.id != self.focused().id && tab.state() == State::Waiting)
            .count()
    }

    pub fn focused_place(&self) -> usize {
        self.focused
    }

    pub fn close(&mut self, id: TabId) -> Closed {
        let Some(place) = self.place_of(id) else {
            return Closed::NotOpen;
        };

        if self.open.len() == 1 {
            return Closed::TheLast;
        }

        self.open.remove(place);

        if place < self.focused || self.focused == self.open.len() {
            self.focused -= 1;
        }

        self.visited.retain(|seen| *seen != id);
        self.note_focused();
        Closed::OneOfSeveral
    }

    pub fn place_of(&self, id: TabId) -> Option<usize> {
        self.open.iter().position(|tab| tab.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::{Closed, Hearing, Mark, Pane, PaneId, State, Tab, TabId, Tabs, Working, who_hears};
    use crate::{Rect, Side};

    fn tab(title: &str) -> Tab {
        Tab::of(Pane::new(title.to_owned()))
    }

    fn pane_of(tabs: &mut Tabs, id: TabId) -> &mut Pane {
        let tab = tabs.tab_mut(id).unwrap();

        tab.pane_mut(tab.focused()).unwrap()
    }

    fn three() -> (Tabs, [TabId; 3]) {
        let mut tabs = Tabs::with_one("first".to_owned());

        let first = tabs.focused().id;
        let second = tabs.open_beside_the_focused(tab("second"));
        let third = tabs.open_beside_the_focused(tab("third"));

        (tabs, [first, second, third])
    }

    #[test]
    fn a_tab_opens_beside_the_focused_one_and_takes_the_focus() {
        let (mut tabs, [first, second, third]) = three();

        assert!(tabs.focus(first));

        let beside = tabs.open_beside_the_focused(tab("beside"));
        let order: Vec<TabId> = tabs.open().iter().map(|tab| tab.id).collect();

        assert_eq!(order, [first, beside, second, third]);
        assert_eq!(tabs.focused().id, beside);
    }

    #[test]
    fn the_focus_goes_round_both_ways() {
        let (mut tabs, [first, _, third]) = three();

        tabs.focus_the_next();

        assert_eq!(tabs.focused().id, first);

        tabs.focus_the_previous();

        assert_eq!(tabs.focused().id, third);
    }

    #[test]
    fn closing_another_tab_leaves_the_focus_where_it_was() {
        let (mut tabs, [first, second, third]) = three();

        assert!(tabs.focus(second));

        assert_eq!(tabs.close(first), Closed::OneOfSeveral);
        assert_eq!(tabs.focused().id, second);
        assert_eq!(tabs.close(third), Closed::OneOfSeveral);
        assert_eq!(tabs.focused().id, second);
    }

    #[test]
    fn closing_the_focused_tab_focuses_the_one_that_takes_its_place() {
        let (mut tabs, [first, second, third]) = three();

        assert!(tabs.focus(second));

        assert_eq!(tabs.close(second), Closed::OneOfSeveral);
        assert_eq!(tabs.focused().id, third);
        assert_eq!(tabs.close(third), Closed::OneOfSeveral);
        assert_eq!(tabs.focused().id, first);
        assert_eq!(tabs.close(third), Closed::NotOpen);
        assert_eq!(tabs.close(first), Closed::TheLast);
    }

    #[test]
    fn a_tab_moved_keeps_the_focus_where_it_was() {
        let (mut tabs, [first, second, third]) = three();
        let order = |tabs: &Tabs| tabs.open().iter().map(|tab| tab.id).collect::<Vec<TabId>>();

        assert!(tabs.focus(second));

        tabs.move_to(third, 0);

        assert_eq!(order(&tabs), [third, first, second]);
        assert_eq!(tabs.focused().id, second);

        tabs.move_to(second, 90);
        tabs.move_to(second, 1);

        assert_eq!(order(&tabs), [third, second, first]);
        assert_eq!(tabs.focused().id, second);
    }

    #[test]
    fn a_tab_from_another_window_leaves_the_focus_where_it_was() {
        let (mut tabs, [first, second, third]) = three();
        let (others, [guest, ..]) = three();

        assert!(tabs.focus(second));

        tabs.insert(others.open()[0].clone(), 0);

        let order: Vec<TabId> = tabs.open().iter().map(|tab| tab.id).collect();

        assert_eq!(order, [guest, first, second, third]);
        assert_eq!(tabs.focused().id, second);
    }

    #[test]
    fn the_tab_that_waits_is_found_going_round_and_never_the_one_looked_at() {
        let (mut tabs, [first, second, third]) = three();

        assert_eq!(tabs.the_one_that_waits(), None);

        pane_of(&mut tabs, second).working = Working::Waiting;
        pane_of(&mut tabs, first).mark = Some(Mark::Waits);

        assert_eq!(tabs.focused().id, third);
        assert_eq!(tabs.the_one_that_waits(), Some(first));
        assert!(tabs.focus(first));
        assert_eq!(tabs.the_one_that_waits(), Some(second));
        assert_eq!(tabs.waiting(), 1);
    }

    #[test]
    fn a_mark_goes_when_its_tab_is_looked_at() {
        let (mut tabs, [first, ..]) = three();

        pane_of(&mut tabs, first).mark = Some(Mark::Called);

        assert!(tabs.focus(first));
        assert!(!tabs.focused().is_marked());
    }

    fn split() -> (Tab, [PaneId; 2]) {
        let mut tab = tab("left");

        let left = tab.focused();
        let other = self::tab("right");
        let right = other.focused();

        tab.join(other, left, Side::Right);
        (tab, [left, right])
    }

    #[test]
    fn a_split_tab_is_named_by_its_focused_pane_and_told_of_by_the_one_that_needs_most() {
        let (mut tab, [left, right]) = split();

        assert_eq!(tab.title(), "right");

        tab.pane_mut(left).unwrap().working = Working::Waiting;
        tab.pane_mut(right).unwrap().working = Working::Going;

        assert_eq!(tab.state(), State::Waiting);
        assert_eq!(tab.title(), "right");
    }

    #[test]
    fn a_pane_taken_out_is_a_tab_and_goes_back_where_it_was() {
        let (mut tab, [left, right]) = split();
        let before = tab.split().clone();

        let out = tab.take_out(right).unwrap();

        assert_eq!((tab.focused(), tab.is_split()), (left, false));
        assert!(tab.take_out(left).is_none());

        tab.put_back(out, before.clone());

        assert_eq!((tab.focused(), tab.split()), (right, &before));
    }

    #[test]
    fn the_pane_that_waits_is_sought_beside_first_and_then_in_other_tabs() {
        let (mut tabs, [first, ..]) = three();
        let (tab, [left, right]) = split();

        tabs.open_beside_the_focused(tab);
        pane_of(&mut tabs, first).working = Working::Waiting;

        let elsewhere = tabs.tab(first).unwrap().focused();

        assert_eq!(tabs.the_pane_that_waits(), Some(elsewhere));

        tabs.pane_mut(right).unwrap().working = Working::Waiting;

        assert_eq!(tabs.the_pane_that_waits(), Some(elsewhere));

        tabs.pane_mut(left).unwrap().working = Working::Waiting;

        assert_eq!(tabs.the_pane_that_waits(), Some(left));
    }

    #[test]
    fn a_pane_that_fills_its_tab_hides_the_others() {
        let (mut tab, [left, right]) = split();

        assert!(tab.is_shown(left) && tab.is_shown(right));

        tab.is_filled_by_one = true;

        assert!(!tab.is_shown(left) && tab.is_shown(right));
    }

    #[test]
    fn a_given_name_survives_pane_focus_title_and_split_changes_and_empty_restores_titles() {
        let (mut tab, [left, right]) = split();

        tab.rename("deploy");

        assert_eq!(tab.given_name(), Some("deploy"));
        assert_eq!(tab.title(), "deploy");
        assert_eq!(tab.name().whole, "deploy");
        assert_eq!(tab.name().folder, None);

        tab.pane_mut(right).unwrap().title = "changed".to_owned();
        tab.pane_mut(right).unwrap().name = crate::Name::of("changed", "", "");
        tab.focus(left);

        assert_eq!(tab.title(), "deploy");
        assert_eq!(tab.name().whole, "deploy");

        tab.pane_mut(left).unwrap().working = Working::Waiting;

        assert_eq!(tab.state(), State::Waiting);
        assert_eq!(tab.title(), "deploy");

        tab.rename("   ");

        assert_eq!(tab.given_name(), None);
        assert_eq!(tab.title(), "left");
    }

    #[test]
    fn a_given_name_is_bounded_and_stripped_of_control_characters() {
        let mut tab = tab("shell");

        tab.rename("  api\x1b[31m\nserver\x07  ");

        assert_eq!(tab.title(), "api[31m server");

        let long = "é".repeat(300);

        tab.rename(&long);

        assert!(tab.title().len() <= 256);
        assert!(!tab.title().is_empty());

        tab.rename("\x00\x1b\n\t");

        assert_eq!(tab.given_name(), None);
        assert_eq!(tab.title(), "shell");
    }

    #[test]
    fn a_pane_given_its_own_tab_has_no_name_and_joining_keeps_the_staying_tabs_name() {
        let (mut tab, [left, right]) = split();

        tab.rename("main");

        let mut other = tab.take_out(right).unwrap();

        assert_eq!(tab.title(), "main");
        assert_eq!(other.given_name(), None);
        assert_eq!(other.title(), "right");

        other.rename("guest");
        tab.join(other, left, Side::Right);

        assert_eq!(tab.given_name(), Some("main"));
        assert_eq!(tab.title(), "main");
    }

    #[test]
    fn typing_in_all_stays_across_tabs_and_joins_and_ends_when_one_pane_is_left() {
        let (mut tab, [left, right]) = split();

        tab.types_in_all = true;

        assert!(tab.is_typing_in_all());

        tab.is_filled_by_one = true;

        assert!(!tab.is_typing_in_all());

        tab.is_filled_by_one = false;

        assert!(tab.is_typing_in_all());

        let mut tabs = Tabs::with(tab);

        let first = tabs.focused().id;

        tabs.open_beside_the_focused(self::tab("other"));

        assert!(!tabs.focused().is_typing_in_all());
        assert!(tabs.tab(first).unwrap().is_typing_in_all());

        tabs.focus(first);

        let moved = tabs.focused().clone();

        assert!(moved.is_typing_in_all());

        let third_tab = self::tab("third");
        let third = third_tab.focused();

        tabs.focused_mut().join(third_tab, right, Side::Below);

        assert!(tabs.focused().is_typing_in_all());

        let split_off = tabs.focused_mut().take_out(third).unwrap();

        assert!(!split_off.types_in_all);
        assert!(tabs.focused().is_typing_in_all());

        tabs.focused_mut().move_beside(right, left, Side::Below);

        assert!(tabs.focused().is_typing_in_all());

        let alone = tabs.focused_mut().take_out(right).unwrap();

        assert!(!alone.types_in_all);
        assert!(!tabs.focused().types_in_all);
        assert!(!tabs.focused().is_typing_in_all());
    }

    #[test]
    fn who_hears_respects_filled_secret_lost_and_ended_panes() {
        let [a, b, c] = [(); 3].map(|()| PaneId::another());
        let plain = |pane, is_focused| Hearing {
            pane,
            is_focused,
            hides_input: false,
            is_lost: false,
            has_ended: false,
        };
        let secret = |pane, is_focused| Hearing {
            hides_input: true,
            ..plain(pane, is_focused)
        };
        let lost = |pane, is_focused| Hearing {
            is_lost: true,
            ..plain(pane, is_focused)
        };
        let ended = |pane, is_focused| Hearing {
            has_ended: true,
            ..plain(pane, is_focused)
        };

        type Case<'a> = (&'a str, bool, bool, Vec<Hearing>, Vec<PaneId>);

        let cases: &[Case<'_>] = &[
            (
                "off sends only to focused",
                false,
                false,
                vec![plain(a, true), plain(b, false)],
                vec![a],
            ),
            (
                "on sends to every plain pane",
                true,
                false,
                vec![plain(a, true), plain(b, false), plain(c, false)],
                vec![a, b, c],
            ),
            (
                "filled sends only to focused",
                true,
                true,
                vec![plain(a, true), plain(b, false)],
                vec![a],
            ),
            (
                "unfocused secret is left out",
                true,
                false,
                vec![plain(a, true), secret(b, false), plain(c, false)],
                vec![a, c],
            ),
            (
                "focused secret leaves out all others",
                true,
                false,
                vec![secret(a, true), plain(b, false), plain(c, false)],
                vec![a],
            ),
            (
                "both secret sends only to focused",
                true,
                false,
                vec![secret(a, true), secret(b, false)],
                vec![a],
            ),
            (
                "unfocused lost pane is passed over",
                true,
                false,
                vec![plain(a, true), lost(b, false), plain(c, false)],
                vec![a, c],
            ),
            (
                "focused lost pane is passed over while others hear",
                true,
                false,
                vec![lost(a, true), plain(b, false)],
                vec![b],
            ),
            (
                "focused lost pane when off sends to none",
                false,
                false,
                vec![lost(a, true), plain(b, false)],
                vec![],
            ),
            (
                "unfocused ended pane is passed over",
                true,
                false,
                vec![plain(a, true), ended(b, false)],
                vec![a],
            ),
            (
                "focused ended pane when off sends to none",
                false,
                false,
                vec![ended(a, true), plain(b, false)],
                vec![],
            ),
            (
                "focused ended pane when on passes over it and secret",
                true,
                false,
                vec![ended(a, true), secret(b, false), plain(c, false)],
                vec![c],
            ),
        ];

        for (label, types_in_all, is_filled_by_one, panes, expected) in cases {
            assert_eq!(
                who_hears(*types_in_all, *is_filled_by_one, panes),
                *expected,
                "{label}"
            );
        }
    }

    #[test]
    fn going_to_the_former_tab_goes_back_and_forth_and_does_nothing_alone() {
        let mut alone = Tabs::with_one("only".to_owned());

        let only = alone.focused().id;

        assert_eq!(alone.former(), None);
        assert!(!alone.focus_the_former());
        assert_eq!(alone.focused().id, only);

        let (mut tabs, [first, second, third]) = three();

        assert!(tabs.focus(first));
        assert_eq!(tabs.former(), Some(third));
        assert!(tabs.focus_the_former());
        assert_eq!(tabs.focused().id, third);
        assert!(tabs.focus_the_former());
        assert_eq!(tabs.focused().id, first);
        assert_eq!(tabs.visited, [second, third, first]);
    }

    #[test]
    fn closing_or_removing_the_former_tab_steps_to_the_one_before_it_and_leaves_no_gone_ids() {
        let (mut tabs, [first, second, third]) = three();

        assert_eq!(tabs.focused().id, third);
        assert_eq!(tabs.former(), Some(second));
        assert_eq!(tabs.close(second), Closed::OneOfSeveral);
        assert!(!tabs.visited.contains(&second));
        assert_eq!(tabs.former(), Some(first));
        assert!(tabs.focus_the_former());
        assert_eq!(tabs.focused().id, first);

        let guest = tabs.open_beside_the_focused(tab("guest"));

        assert_eq!(tabs.focused().id, guest);
        assert_eq!(tabs.former(), Some(first));
        assert_eq!(tabs.close(guest), Closed::OneOfSeveral);
        assert!(!tabs.visited.contains(&guest));
        assert_eq!(tabs.focused().id, third);
        assert_eq!(tabs.former(), Some(first));
        assert!(tabs.focus_the_former());
        assert_eq!(tabs.focused().id, first);
    }

    #[test]
    fn moving_tabs_keeps_the_order_in_which_they_were_focused() {
        let (mut tabs, [first, second, third]) = three();

        assert!(tabs.focus(first));
        assert!(tabs.focus(third));

        tabs.move_to(first, 2);
        tabs.move_to(third, 0);

        assert_eq!(tabs.focused().id, third);
        assert!(tabs.focus_the_former());
        assert_eq!(tabs.focused().id, first);
        assert!(tabs.focus_the_former());
        assert_eq!(tabs.focused().id, third);
        assert_eq!(tabs.visited, [second, first, third]);
    }

    #[test]
    fn swapping_a_pane_keeps_its_focus_and_does_nothing_while_one_fills_the_tab() {
        let (mut tab, [left, right]) = split();
        let whole = Rect::new(0.0, 0.0, 800.0, 600.0);

        assert_eq!(tab.focused(), right);

        tab.is_filled_by_one = true;

        assert!(!tab.swap_beside(Side::Left, whole));
        assert_eq!(tab.split().panes(), [left, right]);

        tab.is_filled_by_one = false;

        assert!(tab.swap_beside(Side::Left, whole));
        assert_eq!(tab.split().panes(), [right, left]);
        assert_eq!(tab.focused(), right);
    }
}
