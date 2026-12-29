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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub id: TabId,
    pub title: String,
    pub is_marked: bool,
    pub working: Working,
}

impl Tab {
    fn new(id: TabId, title: String) -> Self {
        Self {
            id,
            title,
            is_marked: false,
            working: Working::Not,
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

        tab.is_marked = false;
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
    use super::{Closed, TabId, Tabs};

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
    fn a_mark_goes_when_its_tab_is_looked_at() {
        let (mut tabs, [first, ..]) = three();

        tabs.tab_mut(first).unwrap().is_marked = true;

        assert!(tabs.focus(first));
        assert!(!tabs.focused().is_marked);
    }
}
