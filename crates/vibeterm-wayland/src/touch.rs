use crate::Touched;

#[derive(Debug, Default)]
pub(crate) struct Touch {
    ours: Vec<i32>,
    pending: Vec<Touched>,
}

impl Touch {
    pub fn down(&mut self, id: i32, x: f64, y: f64, at: u32, is_ours: bool) {
        if !is_ours {
            return;
        }

        if !self.ours.contains(&id) {
            self.ours.push(id);
        }

        self.pending.push(Touched::Down { id, x, y, at });
    }

    pub fn moved(&mut self, id: i32, x: f64, y: f64) {
        if self.ours.contains(&id) {
            self.pending.push(Touched::Moved { id, x, y });
        }
    }

    pub fn up(&mut self, id: i32) -> bool {
        let Some(place) = self.ours.iter().position(|held| *held == id) else {
            return false;
        };

        self.ours.swap_remove(place);
        self.pending.push(Touched::Up { id });
        true
    }

    pub fn frame(&mut self) -> Vec<Touched> {
        std::mem::take(&mut self.pending)
    }

    pub fn cancel(&mut self) -> Option<Touched> {
        let had_any = !self.ours.is_empty() || !self.pending.is_empty();

        self.ours.clear();
        self.pending.clear();
        had_any.then_some(Touched::Cancelled)
    }
}

#[cfg(test)]
mod tests {
    use super::Touch;
    use crate::Touched;

    #[test]
    fn touches_on_our_surface_are_grouped_until_frame() {
        let mut touch = Touch::default();

        touch.down(1, 10.0, 20.0, 100, true);
        touch.moved(1, 12.0, 24.0);

        assert_eq!(
            touch.frame(),
            [
                Touched::Down {
                    id: 1,
                    x: 10.0,
                    y: 20.0,
                    at: 100,
                },
                Touched::Moved {
                    id: 1,
                    x: 12.0,
                    y: 24.0,
                },
            ]
        );
        assert!(touch.frame().is_empty());

        assert!(touch.up(1));
        assert_eq!(touch.frame(), [Touched::Up { id: 1 }]);
    }

    #[test]
    fn touches_on_another_surface_are_passed_over() {
        let mut touch = Touch::default();

        touch.down(2, 5.0, 6.0, 50, false);
        touch.moved(2, 7.0, 8.0);

        assert!(!touch.up(2));
        assert!(touch.frame().is_empty());
        assert_eq!(touch.cancel(), None);
    }

    #[test]
    fn a_cancel_drops_pending_events_and_ends_every_active_finger() {
        let mut touch = Touch::default();

        touch.down(1, 10.0, 20.0, 100, true);
        touch.frame();
        touch.moved(1, 15.0, 25.0);

        assert_eq!(touch.cancel(), Some(Touched::Cancelled));
        assert!(touch.frame().is_empty());
        assert!(!touch.up(1));
        assert_eq!(touch.cancel(), None);
    }
}
