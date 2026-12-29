use std::time::{Duration, Instant};

use vibeterm_wayland::Touched;

pub(super) const HOLD_AFTER: Duration = Duration::from_millis(500);
const MOVE_THRESHOLD: f64 = 6.0;
const TAP_AGAIN_WITHIN: u32 = 400;
const TAP_AGAIN_NEAR: f64 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Surface,
    Grip,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum TouchAction {
    Halt { x: f64, y: f64 },
    Tap { x: f64, y: f64, at: u32, count: u32 },
    Scroll { x: f64, y: f64, dx: f64, dy: f64 },
    ScrollEnd,
    BeginSelect { x: f64, y: f64 },
    ExtendSelect { x: f64, y: f64 },
    EndSelect,
    DragStart { x: f64, y: f64, at: u32 },
    DragMove { x: f64, y: f64 },
    DragEnd,
    Cancel,
    CancelSelect,
    CancelDrag,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Pending {
        target: Target,
        hold_at: Option<Instant>,
    },
    Scrolling,
    Selecting,
    Dragging,
}

#[derive(Clone, Copy, Debug)]
struct Finger {
    id: i32,
    start: (f64, f64),
    last: (f64, f64),
    at: u32,
    mode: Mode,
}

impl Finger {
    fn scroll(&self, dx: f64, dy: f64) -> TouchAction {
        let (x, y) = self.start;

        TouchAction::Scroll { x, y, dx, dy }
    }
}

#[derive(Clone, Copy, Debug)]
struct LastTap {
    at: u32,
    x: f64,
    y: f64,
    count: u32,
}

#[derive(Debug, Default)]
pub(super) struct Touches {
    active: Option<Finger>,
    last_tap: Option<LastTap>,
}

impl Touches {
    pub fn next_deadline(&self) -> Option<Instant> {
        match self.active?.mode {
            Mode::Pending { hold_at, .. } => hold_at,
            _ => None,
        }
    }

    pub fn take(
        &mut self,
        event: Touched,
        now: Instant,
        target: impl FnOnce(f64, f64) -> Target,
    ) -> Vec<TouchAction> {
        match event {
            Touched::Down { id, x, y, at } => {
                if self.active.is_some() {
                    return Vec::new();
                }

                let target = target(x, y);
                let hold_at = (target == Target::Surface).then_some(now + HOLD_AFTER);

                self.active = Some(Finger {
                    id,
                    start: (x, y),
                    last: (x, y),
                    at,
                    mode: Mode::Pending { target, hold_at },
                });

                vec![TouchAction::Halt { x, y }]
            }

            Touched::Moved { id, x, y } => {
                let Some(finger) = self.active.as_mut().filter(|finger| finger.id == id) else {
                    return Vec::new();
                };

                match finger.mode {
                    Mode::Pending { target, .. } => {
                        let dx = x - finger.start.0;
                        let dy = y - finger.start.1;

                        finger.last = (x, y);

                        if dx.hypot(dy) <= MOVE_THRESHOLD {
                            return Vec::new();
                        }

                        self.last_tap = None;

                        match target {
                            Target::Surface => {
                                finger.mode = Mode::Scrolling;
                                vec![finger.scroll(dx, dy)]
                            }

                            Target::Grip => {
                                finger.mode = Mode::Dragging;
                                vec![
                                    TouchAction::DragStart {
                                        x: finger.start.0,
                                        y: finger.start.1,
                                        at: finger.at,
                                    },
                                    TouchAction::DragMove { x, y },
                                ]
                            }
                        }
                    }

                    Mode::Scrolling => {
                        let dx = x - finger.last.0;
                        let dy = y - finger.last.1;

                        finger.last = (x, y);

                        if dx == 0.0 && dy == 0.0 {
                            Vec::new()
                        } else {
                            vec![finger.scroll(dx, dy)]
                        }
                    }

                    Mode::Selecting => {
                        finger.last = (x, y);
                        vec![TouchAction::ExtendSelect { x, y }]
                    }

                    Mode::Dragging => {
                        finger.last = (x, y);
                        vec![TouchAction::DragMove { x, y }]
                    }
                }
            }

            Touched::Up { id } => {
                if self.active.is_none_or(|finger| finger.id != id) {
                    return Vec::new();
                }

                let finger = self.active.take().unwrap();

                match finger.mode {
                    Mode::Pending { .. } => {
                        let (x, y) = finger.start;

                        let count = self.count_tap(finger.at, x, y);

                        vec![TouchAction::Tap {
                            x,
                            y,
                            at: finger.at,
                            count,
                        }]
                    }

                    Mode::Scrolling => vec![TouchAction::ScrollEnd],
                    Mode::Selecting => vec![TouchAction::EndSelect],
                    Mode::Dragging => vec![TouchAction::DragEnd],
                }
            }

            Touched::Cancelled => {
                self.last_tap = None;

                let Some(finger) = self.active.take() else {
                    return Vec::new();
                };

                match finger.mode {
                    Mode::Pending { .. } | Mode::Scrolling => vec![TouchAction::Cancel],
                    Mode::Selecting => vec![TouchAction::CancelSelect],
                    Mode::Dragging => vec![TouchAction::CancelDrag],
                }
            }
        }
    }

    pub fn tick(&mut self, now: Instant) -> Option<TouchAction> {
        let finger = self.active.as_mut()?;

        let Mode::Pending {
            hold_at: Some(due), ..
        } = finger.mode
        else {
            return None;
        };

        if now < due {
            return None;
        }

        finger.mode = Mode::Selecting;
        self.last_tap = None;

        let (x, y) = finger.last;

        Some(TouchAction::BeginSelect { x, y })
    }

    fn count_tap(&mut self, at: u32, x: f64, y: f64) -> u32 {
        let count = match self.last_tap {
            Some(last)
                if at.wrapping_sub(last.at) < TAP_AGAIN_WITHIN
                    && (last.x - x).hypot(last.y - y) < TAP_AGAIN_NEAR =>
            {
                last.count % 3 + 1
            }

            _ => 1,
        };

        self.last_tap = Some(LastTap { at, x, y, count });
        count
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use vibeterm_wayland::Touched;

    use super::{HOLD_AFTER, Target, TouchAction, Touches};

    #[test]
    fn a_short_touch_is_a_tap_and_two_or_three_count_up() {
        let mut touches = Touches::default();
        let t0 = Instant::now();

        let actions = touches.take(
            Touched::Down {
                id: 0,
                x: 100.0,
                y: 200.0,
                at: 1000,
            },
            t0,
            |_, _| Target::Surface,
        );

        assert_eq!(actions, [TouchAction::Halt { x: 100.0, y: 200.0 }]);
        assert_eq!(touches.next_deadline(), Some(t0 + HOLD_AFTER));

        let actions = touches.take(
            Touched::Up { id: 0 },
            t0 + Duration::from_millis(50),
            |_, _| Target::Surface,
        );

        assert_eq!(
            actions,
            [TouchAction::Tap {
                x: 100.0,
                y: 200.0,
                at: 1000,
                count: 1,
            }]
        );
        assert_eq!(touches.next_deadline(), None);

        touches.take(
            Touched::Down {
                id: 1,
                x: 104.0,
                y: 202.0,
                at: 1200,
            },
            t0 + Duration::from_millis(200),
            |_, _| Target::Surface,
        );

        let second = touches.take(
            Touched::Up { id: 1 },
            t0 + Duration::from_millis(240),
            |_, _| Target::Surface,
        );

        assert_eq!(
            second,
            [TouchAction::Tap {
                x: 104.0,
                y: 202.0,
                at: 1200,
                count: 2,
            }]
        );

        touches.take(
            Touched::Down {
                id: 2,
                x: 102.0,
                y: 199.0,
                at: 1400,
            },
            t0 + Duration::from_millis(400),
            |_, _| Target::Surface,
        );

        let third = touches.take(
            Touched::Up { id: 2 },
            t0 + Duration::from_millis(430),
            |_, _| Target::Surface,
        );

        assert_eq!(
            third,
            [TouchAction::Tap {
                x: 102.0,
                y: 199.0,
                at: 1400,
                count: 3,
            }]
        );

        touches.take(
            Touched::Down {
                id: 3,
                x: 102.0,
                y: 199.0,
                at: 2500,
            },
            t0 + Duration::from_millis(1500),
            |_, _| Target::Surface,
        );

        let later = touches.take(
            Touched::Up { id: 3 },
            t0 + Duration::from_millis(1540),
            |_, _| Target::Surface,
        );

        assert_eq!(
            later,
            [TouchAction::Tap {
                x: 102.0,
                y: 199.0,
                at: 2500,
                count: 1,
            }]
        );
    }

    #[test]
    fn moving_past_the_threshold_scrolls_what_it_began_on_and_lifting_coasts() {
        let mut touches = Touches::default();
        let t0 = Instant::now();

        touches.take(
            Touched::Down {
                id: 0,
                x: 50.0,
                y: 100.0,
                at: 100,
            },
            t0,
            |_, _| Target::Surface,
        );

        let tiny = touches.take(
            Touched::Moved {
                id: 0,
                x: 51.0,
                y: 102.0,
            },
            t0 + Duration::from_millis(16),
            |_, _| Target::Surface,
        );

        assert!(tiny.is_empty());

        let first = touches.take(
            Touched::Moved {
                id: 0,
                x: 52.0,
                y: 120.0,
            },
            t0 + Duration::from_millis(32),
            |_, _| Target::Surface,
        );

        assert_eq!(
            first,
            [TouchAction::Scroll {
                x: 50.0,
                y: 100.0,
                dx: 2.0,
                dy: 20.0,
            }]
        );
        assert_eq!(touches.next_deadline(), None);

        let next = touches.take(
            Touched::Moved {
                id: 0,
                x: 52.0,
                y: 135.0,
            },
            t0 + Duration::from_millis(48),
            |_, _| Target::Surface,
        );

        assert_eq!(
            next,
            [TouchAction::Scroll {
                x: 50.0,
                y: 100.0,
                dx: 0.0,
                dy: 15.0,
            }]
        );

        let lifted = touches.take(
            Touched::Up { id: 0 },
            t0 + Duration::from_millis(60),
            |_, _| Target::Surface,
        );

        assert_eq!(lifted, [TouchAction::ScrollEnd]);
    }

    #[test]
    fn holding_still_selects_and_moving_extends_until_lifted() {
        let mut touches = Touches::default();
        let t0 = Instant::now();

        touches.take(
            Touched::Down {
                id: 0,
                x: 80.0,
                y: 90.0,
                at: 100,
            },
            t0,
            |_, _| Target::Surface,
        );

        assert_eq!(touches.tick(t0 + Duration::from_millis(400)), None);
        assert_eq!(
            touches.tick(t0 + HOLD_AFTER),
            Some(TouchAction::BeginSelect { x: 80.0, y: 90.0 })
        );
        assert_eq!(touches.next_deadline(), None);

        let moved = touches.take(
            Touched::Moved {
                id: 0,
                x: 140.0,
                y: 95.0,
            },
            t0 + HOLD_AFTER + Duration::from_millis(20),
            |_, _| Target::Surface,
        );

        assert_eq!(moved, [TouchAction::ExtendSelect { x: 140.0, y: 95.0 }]);

        let lifted = touches.take(
            Touched::Up { id: 0 },
            t0 + HOLD_AFTER + Duration::from_millis(40),
            |_, _| Target::Surface,
        );

        assert_eq!(lifted, [TouchAction::EndSelect]);
    }

    #[test]
    fn a_second_finger_ends_nothing_and_does_nothing() {
        let mut touches = Touches::default();
        let t0 = Instant::now();

        touches.take(
            Touched::Down {
                id: 0,
                x: 40.0,
                y: 40.0,
                at: 10,
            },
            t0,
            |_, _| Target::Surface,
        );

        assert!(
            touches
                .take(
                    Touched::Down {
                        id: 1,
                        x: 200.0,
                        y: 200.0,
                        at: 20,
                    },
                    t0 + Duration::from_millis(10),
                    |_, _| Target::Surface,
                )
                .is_empty()
        );
        assert!(
            touches
                .take(
                    Touched::Moved {
                        id: 1,
                        x: 250.0,
                        y: 250.0,
                    },
                    t0 + Duration::from_millis(20),
                    |_, _| Target::Surface,
                )
                .is_empty()
        );
        assert!(
            touches
                .take(
                    Touched::Up { id: 1 },
                    t0 + Duration::from_millis(30),
                    |_, _| Target::Surface,
                )
                .is_empty()
        );

        let first = touches.take(
            Touched::Up { id: 0 },
            t0 + Duration::from_millis(40),
            |_, _| Target::Surface,
        );

        assert_eq!(
            first,
            [TouchAction::Tap {
                x: 40.0,
                y: 40.0,
                at: 10,
                count: 1,
            }]
        );
    }

    #[test]
    fn a_cancel_in_each_state_leaves_no_click_no_coast_and_no_copy() {
        let t0 = Instant::now();

        let mut pending = Touches::default();

        pending.take(
            Touched::Down {
                id: 0,
                x: 10.0,
                y: 10.0,
                at: 1,
            },
            t0,
            |_, _| Target::Surface,
        );

        assert_eq!(
            pending.take(Touched::Cancelled, t0, |_, _| Target::Surface),
            [TouchAction::Cancel]
        );
        assert_eq!(pending.next_deadline(), None);

        let mut scrolling = Touches::default();

        scrolling.take(
            Touched::Down {
                id: 0,
                x: 10.0,
                y: 10.0,
                at: 1,
            },
            t0,
            |_, _| Target::Surface,
        );
        scrolling.take(
            Touched::Moved {
                id: 0,
                x: 10.0,
                y: 30.0,
            },
            t0,
            |_, _| Target::Surface,
        );

        assert_eq!(
            scrolling.take(Touched::Cancelled, t0, |_, _| Target::Surface),
            [TouchAction::Cancel]
        );

        let mut selecting = Touches::default();

        selecting.take(
            Touched::Down {
                id: 0,
                x: 10.0,
                y: 10.0,
                at: 1,
            },
            t0,
            |_, _| Target::Surface,
        );
        selecting.tick(t0 + HOLD_AFTER);

        assert_eq!(
            selecting.take(Touched::Cancelled, t0 + HOLD_AFTER, |_, _| Target::Surface),
            [TouchAction::CancelSelect]
        );

        let mut dragging = Touches::default();

        dragging.take(
            Touched::Down {
                id: 0,
                x: 10.0,
                y: 10.0,
                at: 1,
            },
            t0,
            |_, _| Target::Grip,
        );
        dragging.take(
            Touched::Moved {
                id: 0,
                x: 30.0,
                y: 10.0,
            },
            t0,
            |_, _| Target::Grip,
        );

        assert_eq!(
            dragging.take(Touched::Cancelled, t0, |_, _| Target::Grip),
            [TouchAction::CancelDrag]
        );
    }

    #[test]
    fn moving_from_a_grip_drags_it_and_tapping_it_clicks() {
        let mut touches = Touches::default();
        let t0 = Instant::now();

        touches.take(
            Touched::Down {
                id: 0,
                x: 100.0,
                y: 10.0,
                at: 50,
            },
            t0,
            |_, _| Target::Grip,
        );

        assert_eq!(touches.next_deadline(), None);

        let dragged = touches.take(
            Touched::Moved {
                id: 0,
                x: 120.0,
                y: 10.0,
            },
            t0 + Duration::from_millis(16),
            |_, _| Target::Grip,
        );

        assert_eq!(
            dragged,
            [
                TouchAction::DragStart {
                    x: 100.0,
                    y: 10.0,
                    at: 50,
                },
                TouchAction::DragMove { x: 120.0, y: 10.0 },
            ]
        );

        let ended = touches.take(
            Touched::Up { id: 0 },
            t0 + Duration::from_millis(32),
            |_, _| Target::Grip,
        );

        assert_eq!(ended, [TouchAction::DragEnd]);

        touches.take(
            Touched::Down {
                id: 1,
                x: 100.0,
                y: 10.0,
                at: 200,
            },
            t0 + Duration::from_millis(150),
            |_, _| Target::Grip,
        );

        let tapped = touches.take(
            Touched::Up { id: 1 },
            t0 + Duration::from_millis(180),
            |_, _| Target::Grip,
        );

        assert_eq!(
            tapped,
            [TouchAction::Tap {
                x: 100.0,
                y: 10.0,
                at: 200,
                count: 1,
            }]
        );
    }
}
