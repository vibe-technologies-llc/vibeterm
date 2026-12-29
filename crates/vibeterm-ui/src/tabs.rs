pub const PULSES: usize = 9;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct TabId(u64);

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
pub struct Tab {
    pub id: TabId,
    pub title: String,
    pub mark: Option<Mark>,
    pub working: Working,
    pub says: String,
    pub time: String,
    pub pulse: Option<[u8; PULSES]>,
    pub has_just_called: bool,
}

impl Tab {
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

    fn new(id: TabId, title: String) -> Self {
        Self {
            id,
            title,
            mark: None,
            working: Working::Not,
            says: String::new(),
            time: String::new(),
            pulse: None,
            has_just_called: false,
        }
    }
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
    next: u64,
}

impl Tabs {
    pub fn with_one(title: String) -> Self {
        Self {
            open: vec![Tab::new(TabId(0), title)],
            focused: 0,
            next: 1,
        }
    }

    pub fn open(&self) -> &[Tab] {
        &self.open
    }

    pub fn focused(&self) -> &Tab {
        &self.open[self.focused]
    }

    pub fn open_beside_the_focused(&mut self, title: String) -> TabId {
        let id = TabId(self.next);

        self.next += 1;
        self.focused += 1;
        self.open.insert(self.focused, Tab::new(id, title));

        id
    }

    pub fn tab_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.open.iter_mut().find(|tab| tab.id == id)
    }

    pub fn focus(&mut self, id: TabId) -> bool {
        self.place_of(id).is_some_and(|place| self.focus_at(place))
    }

    pub fn focus_at(&mut self, place: usize) -> bool {
        let Some(tab) = self.open.get_mut(place) else {
            return false;
        };

        tab.mark = tab.mark.filter(|mark| *mark == Mark::Waits);
        self.focused = place;
        true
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

        Closed::OneOfSeveral
    }

    pub fn place_of(&self, id: TabId) -> Option<usize> {
        self.open.iter().position(|tab| tab.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::{Closed, Mark, TabId, Tabs, Working};

    fn three() -> (Tabs, [TabId; 3]) {
        let mut tabs = Tabs::with_one("first".to_owned());

        let first = tabs.focused().id;
        let second = tabs.open_beside_the_focused("second".to_owned());
        let third = tabs.open_beside_the_focused("third".to_owned());

        (tabs, [first, second, third])
    }

    #[test]
    fn a_tab_opens_beside_the_focused_one_and_takes_the_focus() {
        let (mut tabs, [first, second, third]) = three();

        assert!(tabs.focus(first));

        let beside = tabs.open_beside_the_focused("beside".to_owned());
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
    fn the_tab_that_waits_is_found_going_round_and_never_the_one_looked_at() {
        let (mut tabs, [first, second, third]) = three();

        assert_eq!(tabs.the_one_that_waits(), None);

        tabs.tab_mut(second).unwrap().working = Working::Waiting;
        tabs.tab_mut(first).unwrap().mark = Some(Mark::Waits);

        assert_eq!(tabs.focused().id, third);
        assert_eq!(tabs.the_one_that_waits(), Some(first));
        assert!(tabs.focus(first));
        assert_eq!(tabs.the_one_that_waits(), Some(second));
        assert_eq!(tabs.waiting(), 1);
    }

    #[test]
    fn a_mark_goes_when_its_tab_is_looked_at() {
        let (mut tabs, [first, ..]) = three();

        tabs.tab_mut(first).unwrap().mark = Some(Mark::Called);

        assert!(tabs.focus(first));
        assert_eq!(tabs.focused().mark, None);
    }
}
