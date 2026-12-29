#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct TabId(u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tab {
    pub id: TabId,
    pub title: String,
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
            open: vec![Tab {
                id: TabId(0),
                title,
            }],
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
        self.open.insert(self.focused, Tab { id, title });

        id
    }

    pub fn focus(&mut self, id: TabId) -> bool {
        let Some(place) = self.place_of(id) else {
            return false;
        };

        self.focused = place;
        true
    }

    pub fn focus_the_next(&mut self) {
        self.focused = (self.focused + 1) % self.open.len();
    }

    pub fn focus_the_previous(&mut self) {
        self.focused = (self.focused + self.open.len() - 1) % self.open.len();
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

    fn place_of(&self, id: TabId) -> Option<usize> {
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
}
