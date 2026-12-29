use std::{
    collections::HashMap,
    f32::consts::TAU,
    time::{Duration, Instant},
};

use vibeterm_config::CursorMotion;
use vibeterm_core::Rgb;

use crate::{Along, Entrance, Glider, Moving, Rect, Shape, Size, Tint};

const A_FRAME: Duration = Duration::from_millis(16);
const A_STEP_AROUND: Duration = Duration::from_millis(300);
const A_STEP_OF_THE_SPINNER: Duration = Duration::from_millis(110);
const A_HOP: Duration = Duration::from_millis(1100);
const THERE_AND_BACK: Duration = Duration::from_millis(2400);
const GLIDES_IN: f32 = 0.045;
const ENTERS_IN: f32 = 0.05;
const LONGEST_STEP: f32 = 0.05;
const FIRST_STEP: f32 = 0.016;
const NEAR_ENOUGH: f32 = 0.5;
const GLOW: f32 = 0.2;
const RESTING_SQUARE: f32 = 0.3;
const SPINNER: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];

#[derive(Clone, Copy, Debug)]
struct Gliding {
    shown: Rect,
    last: Option<Instant>,
    is_seen: bool,
}

#[derive(Clone, Copy, Debug)]
struct Entering {
    since: Instant,
    is_seen: bool,
}

#[derive(Debug, Default)]
pub struct Mover {
    began: Option<Instant>,
    gliding: HashMap<Glider, Gliding>,
    entering: HashMap<Entrance, Entering>,
    hopping: Option<(f32, Instant)>,
    wakes_at: Option<Instant>,
}

#[derive(Clone, Copy, Debug)]
struct Offset {
    x: f32,
    y: f32,
    opacity: f32,
}

impl Offset {
    const NONE: Self = Self {
        x: 0.0,
        y: 0.0,
        opacity: 1.0,
    };

    fn rect(&self, rect: Rect) -> Rect {
        rect.moved(self.x, self.y)
    }

    fn tint(&self, tint: Tint) -> Tint {
        tint.faded(self.opacity)
    }

    fn applied(&self, shape: &Shape) -> Shape {
        let mut shape = shape.clone();

        match &mut shape {
            Shape::Fill { rect, tint, .. }
            | Shape::Light { rect, tint, .. }
            | Shape::Border { rect, tint, .. }
            | Shape::Shadow { rect, tint, .. }
            | Shape::Icon { rect, tint, .. } => {
                *rect = self.rect(*rect);
                *tint = self.tint(*tint);
            }

            Shape::Text { x, y, tint, .. } => {
                *x += self.x;
                *y += self.y;
                *tint = self.tint(*tint);
            }

            Shape::ClipTo(rect) => *rect = rect.map(|rect| self.rect(rect)),
            Shape::Moving(_) => {}
        }

        shape
    }
}

impl Mover {
    pub fn place(
        &mut self,
        shapes: &[Shape],
        now: Instant,
        is_still: bool,
        into: &mut Vec<Shape>,
    ) -> Option<Instant> {
        let began = *self.began.get_or_insert(now);

        let mut by = Offset::NONE;
        let mut outer = None;

        self.wakes_at = None;
        self.gliding
            .values_mut()
            .for_each(|gliding| gliding.is_seen = false);
        self.entering
            .values_mut()
            .for_each(|entering| entering.is_seen = false);

        for shape in shapes {
            let moving = match shape {
                Shape::Moving(moving) => moving,

                Shape::ClipTo(rect) => {
                    let rect = rect.map(|rect| by.rect(rect));

                    into.push(Shape::ClipTo(narrowed(rect, outer)));
                    continue;
                }

                shape => {
                    into.push(by.applied(shape));
                    continue;
                }
            };

            match moving {
                Moving::Gliding {
                    who,
                    along,
                    rect,
                    tint,
                    radius,
                    lifted,
                } => {
                    let rect = by.rect(*rect);
                    let shown = self.glided(*who, *along, rect, now, is_still);

                    if let Some(lifted) = lifted.filter(|lifted| lifted.reach > 0.0) {
                        into.push(Shape::Shadow {
                            rect: shown,
                            reach: lifted.reach,
                            tint: Tint::solid(Rgb::new(0, 0, 0)).faded(0.45),
                        });
                    }

                    into.push(Shape::Fill {
                        rect: shown,
                        tint: by.tint(*tint),
                        radius: *radius,
                    });

                    if let Some(lifted) = lifted {
                        into.push(Shape::Border {
                            rect: shown,
                            tint: by.tint(Tint::solid(lifted.edge)),
                            radius: *radius,
                            width: lifted.width,
                        });
                    }
                }

                Moving::ClipTo(who) => {
                    outer = self.gliding.get(who).map(|gliding| gliding.shown);
                    into.push(Shape::ClipTo(outer));
                }

                Moving::Unclip => {
                    outer = None;
                    into.push(Shape::ClipTo(None));
                }

                Moving::Sweep { rect, tint, radius } => {
                    let rect = by.rect(*rect);
                    let tint = by.tint(*tint);

                    into.push(if is_still {
                        Shape::Fill {
                            rect,
                            tint: tint.faded(0.6),
                            radius: *radius,
                        }
                    } else {
                        self.wake_at(now + A_FRAME);

                        let turn = (now - began).as_secs_f32() / THERE_AND_BACK.as_secs_f32();

                        Shape::Light {
                            rect,
                            tint,
                            radius: *radius,
                            middle: rect.width * (0.5 - 0.5 * (turn * TAU).cos()),
                            reach: rect.width * GLOW,
                            gaps: None,
                        }
                    });
                }

                Moving::Orbit { rect, tint } => {
                    let step = self.step(began, now, A_STEP_AROUND, is_still);

                    for (place, square) in (0..).zip(squares(by.rect(*rect))) {
                        let is_lit = is_still || place == step % 4;
                        let opacity = if is_lit { 1.0 } else { RESTING_SQUARE };

                        into.push(Shape::Fill {
                            rect: square,
                            tint: by.tint(*tint).faded(opacity),
                            radius: (square.width / 5.0).round(),
                        });
                    }
                }

                Moving::Spinner { x, y, tint, behind } => {
                    let step = self.step(began, now, A_STEP_OF_THE_SPINNER, is_still);

                    into.push(Shape::Text {
                        x: x + by.x,
                        y: y + by.y,
                        text: SPINNER[step % SPINNER.len()].to_owned(),
                        size: Size::Plain,
                        tint: by.tint(*tint),
                        behind: *behind,
                        is_bold: false,
                    });
                }

                Moving::Hop {
                    stops,
                    tint,
                    motion,
                } => {
                    let step = self.step(began, now, A_HOP, is_still);

                    if let Some(to) = stops.get(step % stops.len().max(1)) {
                        let to = by.rect(*to);
                        let rect = self.hopped(to, *motion, now, is_still);

                        into.push(Shape::Fill {
                            rect,
                            tint: by.tint(*tint),
                            radius: 0.0,
                        });
                    }
                }

                Moving::Enter { who, from } => by = self.entered(*who, *from, now, is_still),
                Moving::Entered => by = Offset::NONE,
            }
        }

        self.gliding.retain(|_, gliding| gliding.is_seen);
        self.entering.retain(|_, entering| entering.is_seen);
        self.wakes_at
    }

    fn wake_at(&mut self, at: Instant) {
        self.wakes_at = Some(self.wakes_at.map_or(at, |sooner| sooner.min(at)));
    }

    fn step(&mut self, began: Instant, now: Instant, each: Duration, is_still: bool) -> usize {
        if is_still {
            return 0;
        }

        let step = (now - began).as_millis() / each.as_millis();

        self.wake_at(began + each * (step as u32 + 1));
        step as usize
    }

    fn glided(
        &mut self,
        who: Glider,
        along: Along,
        to: Rect,
        now: Instant,
        is_still: bool,
    ) -> Rect {
        let settled = Gliding {
            shown: to,
            last: None,
            is_seen: true,
        };
        let gliding = self.gliding.entry(who).or_insert(settled);

        gliding.is_seen = true;

        let step = step_since(gliding.last, now);
        let kept = (-step / GLIDES_IN).exp();
        let nearer = |from: f32, to: f32| to + (from - to) * kept;
        let from = gliding.shown;

        let shown = match along {
            Along::Across => Rect {
                x: nearer(from.x, to.x),
                width: nearer(from.width, to.width),
                ..to
            },
            Along::Down => Rect {
                y: nearer(from.y, to.y),
                height: nearer(from.height, to.height),
                ..to
            },

            Along::Size => {
                let width = nearer(from.width, to.width);

                Rect {
                    x: to.x + (to.width - width) / 2.0,
                    width,
                    height: nearer(from.height, to.height),
                    ..to
                }
            }
        };

        if is_still || is_near(shown, to) {
            *gliding = settled;
            return to;
        }

        gliding.shown = shown;
        gliding.last = Some(now);
        self.wake_at(now + A_FRAME);
        rounded(shown)
    }

    fn hopped(&mut self, to: Rect, motion: CursorMotion, now: Instant, is_still: bool) -> Rect {
        let (from, last) = self.hopping.unwrap_or((to.x, now));

        let step = (now - last).as_secs_f32().min(LONGEST_STEP);
        let left = to.x + (from - to.x) * (-step / (1.6 * GLIDES_IN)).exp();

        let is_there =
            is_still || motion == CursorMotion::None || (left - to.x).abs() < NEAR_ENOUGH;
        let left = if is_there { to.x } else { left };

        self.hopping = Some((left, now));

        if !is_there {
            self.wake_at(now + A_FRAME);
        }

        match motion {
            CursorMotion::Trail => Rect {
                x: left.min(to.x).round(),
                width: (to.width + (left - to.x).abs()).round(),
                ..to
            },
            _ => Rect {
                x: left.round(),
                ..to
            },
        }
    }

    fn entered(&mut self, who: Entrance, from: (f32, f32), now: Instant, is_still: bool) -> Offset {
        let entering = self.entering.entry(who).or_insert(Entering {
            since: now,
            is_seen: true,
        });

        entering.is_seen = true;

        if is_still {
            return Offset::NONE;
        }

        let since = (now - entering.since).as_secs_f32();
        let left = (-(since + FIRST_STEP) / ENTERS_IN).exp();

        if left < 0.01 {
            return Offset::NONE;
        }

        self.wake_at(now + A_FRAME);

        Offset {
            x: (from.0 * left).round(),
            y: (from.1 * left).round(),
            opacity: 1.0 - left,
        }
    }
}

fn step_since(last: Option<Instant>, now: Instant) -> f32 {
    last.map_or(FIRST_STEP, |last| {
        now.saturating_duration_since(last)
            .as_secs_f32()
            .min(LONGEST_STEP)
    })
}

fn is_near(one: Rect, other: Rect) -> bool {
    [
        one.x - other.x,
        one.y - other.y,
        one.width - other.width,
        one.height - other.height,
    ]
    .iter()
    .all(|away| away.abs() < NEAR_ENOUGH)
}

fn rounded(rect: Rect) -> Rect {
    let x = rect.x.round();
    let y = rect.y.round();

    Rect::new(
        x,
        y,
        (rect.right().round() - x).max(0.0),
        (rect.bottom().round() - y).max(0.0),
    )
}

fn narrowed(rect: Option<Rect>, outer: Option<Rect>) -> Option<Rect> {
    match (rect, outer) {
        (Some(rect), Some(outer)) => Some(rect.shared_with(&outer)),
        (rect, outer) => rect.or(outer),
    }
}

fn squares(within: Rect) -> [Rect; 4] {
    let side = (within.width * 5.0 / 14.0).round();
    let far = within.width - side - (within.width / 14.0).round();
    let near = (within.width / 14.0).round();
    let square = |x: f32, y: f32| Rect::new(within.x + x, within.y + y, side, side);

    [
        square(near, near),
        square(far, near),
        square(far, far),
        square(near, far),
    ]
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use vibeterm_core::Rgb;

    use super::Mover;
    use crate::{Along, Entrance, Glider, Moving, Rect, Shape, Tint};

    const FRAME: Duration = Duration::from_millis(16);
    const TINT: Tint = Tint::solid(Rgb::new(200, 0, 90));

    fn lens(x: f32) -> Shape {
        Shape::Moving(Moving::Gliding {
            who: Glider::Lens,
            along: Along::Across,
            rect: Rect::new(x, 5.0, 100.0, 26.0),
            tint: TINT,
            radius: 7.0,
            lifted: None,
        })
    }

    fn placed(
        mover: &mut Mover,
        shapes: &[Shape],
        now: Instant,
        is_still: bool,
    ) -> (Vec<Rect>, bool) {
        let mut into = Vec::new();

        let wakes = mover.place(shapes, now, is_still, &mut into);

        let rects = into
            .iter()
            .filter_map(|shape| match shape {
                Shape::Fill { rect, .. } | Shape::Light { rect, .. } => Some(*rect),
                _ => None,
            })
            .collect();

        (rects, wakes.is_some())
    }

    #[test]
    fn what_glides_starts_where_it_is_goes_on_its_way_and_rests_there() {
        let mut mover = Mover::default();
        let start = Instant::now();

        let (first, moves) = placed(&mut mover, &[lens(10.0)], start, false);

        assert_eq!((first[0].x, moves), (10.0, false));

        let (on_its_way, moves) = placed(&mut mover, &[lens(300.0)], start + FRAME, false);

        assert!(on_its_way[0].x > 10.0 && on_its_way[0].x < 300.0);
        assert!(moves);

        let (last, moves) = (2..60)
            .map(|frame| placed(&mut mover, &[lens(300.0)], start + frame * FRAME, false))
            .last()
            .unwrap();

        assert_eq!((last[0].x, moves), (300.0, false));
    }

    #[test]
    fn nothing_moves_and_nothing_wakes_where_no_motion_is_wanted() {
        let mut mover = Mover::default();
        let start = Instant::now();
        let around = Rect::new(0.0, 0.0, 14.0, 14.0);

        let shapes = |x: f32| {
            [
                Shape::Moving(Moving::Enter {
                    who: Entrance::Settings,
                    from: (90.0, 0.0),
                }),
                lens(x),
                Shape::Moving(Moving::Entered),
                Shape::Moving(Moving::Sweep {
                    rect: around,
                    tint: TINT,
                    radius: 0.0,
                }),
                Shape::Moving(Moving::Orbit {
                    rect: around,
                    tint: TINT,
                }),
            ]
        };

        placed(&mut mover, &shapes(10.0), start, true);

        let (rects, moves) = placed(&mut mover, &shapes(300.0), start + FRAME, true);

        assert_eq!(rects[0].x, 300.0);
        assert_eq!(rects.len(), 6);
        assert!(!moves);
    }

    #[test]
    fn what_enters_comes_from_its_side_once_and_again_after_it_left() {
        let mut mover = Mover::default();
        let start = Instant::now();
        let entering = [
            Shape::Moving(Moving::Enter {
                who: Entrance::Message,
                from: (0.0, 40.0),
            }),
            Shape::Fill {
                rect: Rect::new(0.0, 100.0, 10.0, 10.0),
                tint: TINT,
                radius: 0.0,
            },
            Shape::Moving(Moving::Entered),
        ];

        let (first, _) = placed(&mut mover, &entering, start, false);
        let (later, moves) = placed(&mut mover, &entering, start + 40 * FRAME, false);

        assert!(first[0].y > 110.0);
        assert_eq!((later[0].y, moves), (100.0, false));

        placed(&mut mover, &[], start + 41 * FRAME, false);

        let (again, _) = placed(&mut mover, &entering, start + 42 * FRAME, false);

        assert!(again[0].y > 110.0);
    }

    #[test]
    fn what_is_in_a_shape_that_grows_is_never_shown_outside_it() {
        let mut mover = Mover::default();
        let start = Instant::now();
        let island = |height: f32| {
            [
                Shape::Moving(Moving::Gliding {
                    who: Glider::Island,
                    along: Along::Size,
                    rect: Rect::new(100.0, 5.0, 200.0, height),
                    tint: TINT,
                    radius: 15.0,
                    lifted: None,
                }),
                Shape::Moving(Moving::ClipTo(Glider::Island)),
                Shape::ClipTo(Some(Rect::new(110.0, 40.0, 180.0, 400.0))),
                Shape::Moving(Moving::Unclip),
            ]
        };

        placed(&mut mover, &island(30.0), start, false);

        let mut into = Vec::new();

        mover.place(&island(500.0), start + FRAME, false, &mut into);

        let Shape::Fill { rect: shown, .. } = &into[0] else {
            panic!("the island is not there");
        };
        let clips: Vec<Option<Rect>> = into
            .iter()
            .filter_map(|shape| match shape {
                Shape::ClipTo(rect) => Some(*rect),
                _ => None,
            })
            .collect();

        assert!(shown.height > 30.0 && shown.height < 500.0);
        assert!(clips[1].unwrap().bottom() <= shown.bottom() + 1.0);
        assert_eq!(clips[2], None);
    }
}
