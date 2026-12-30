use std::{
    f32::consts::TAU,
    time::{Duration, Instant},
};

use crate::{Measure, Rect, Shape, Sketch, Tint, Working};

const THERE_AND_BACK: Duration = Duration::from_millis(2400);
const APPEARS_IN: f32 = 0.08;
const FILLS_IN: f32 = 0.12;
const LONGEST_STEP: f32 = 0.05;
const FIRST_STEP: f32 = 0.016;
const GLOW: f32 = 0.18;
const FAINT_TRACK: f32 = 0.16;
const STILL_AND_GOING: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Track {
    pub rect: Rect,
    pub radius: f32,
}

impl Track {
    pub fn of(body: Rect, aside: f32, is_under_a_bar: bool, measure: &Measure) -> Self {
        let height = measure.of(2.0).max(2.0).round();
        let under = measure.of(if is_under_a_bar { -3.0 } else { 3.0 });

        Self {
            rect: Rect::new(
                body.x + aside,
                body.y + under,
                (body.width - 2.0 * aside).max(0.0),
                height,
            ),
            radius: height / 2.0,
        }
    }

    fn lit(&self, width: f32, tint: Tint, glow: Option<f32>) -> Shape {
        Shape::Light {
            rect: Rect { width, ..self.rect },
            tint,
            radius: self.radius,
            middle: glow.unwrap_or(0.0),
            reach: glow.map_or(0.0, |_| self.rect.width * GLOW),
            gaps: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meter {
    shown: Working,
    since: Option<Instant>,
    last: Option<Instant>,
    share: f32,
    opacity: f32,
}

impl Meter {
    pub fn draw(
        &mut self,
        working: Working,
        track: &Track,
        now: Instant,
        is_still: bool,
        on: &mut Sketch<'_>,
    ) -> bool {
        let is_moving = self.go_on(working, now, is_still);

        if self.opacity == 0.0 {
            return is_moving;
        }

        let colour = match self.shown {
            Working::Failed => on.wear.danger,
            Working::Paused(_) | Working::Waiting => on.wear.warning,
            _ => on.wear.accent,
        };

        let tint = |opacity: f32| Tint::solid(colour).faded(self.opacity * opacity);
        let whole = track.rect.width;

        on.shapes.push(track.lit(whole, tint(FAINT_TRACK), None));

        on.shapes.push(match (self.shown, is_still) {
            (Working::Going, true) => track.lit(whole, tint(STILL_AND_GOING), None),
            (Working::Going, false) => track.lit(whole, tint(1.0), Some(self.middle(whole, now))),
            _ => track.lit((whole * self.share).round(), tint(1.0), None),
        });

        is_moving
    }

    fn go_on(&mut self, working: Working, now: Instant, is_still: bool) -> bool {
        let is_there = working != Working::Not;

        if !is_there && self.opacity == 0.0 {
            return false;
        }

        if is_there {
            if self.opacity == 0.0 || self.shown == Working::Going && working != Working::Going {
                self.share = 0.0;
            }

            if self.since.is_none() || self.shown != Working::Going {
                self.since = Some(now);
            }

            self.shown = working;
        }

        let share = match self.shown {
            Working::Somewhat(percent) | Working::Paused(percent) => {
                f32::from(percent.min(100)) / 100.0
            }

            _ => 1.0,
        };
        let opacity = f32::from(u8::from(is_there));

        if is_still {
            self.share = share;
            self.opacity = opacity;
            self.last = None;
            return false;
        }

        let step = self.last.map_or(FIRST_STEP, |last| {
            now.saturating_duration_since(last)
                .as_secs_f32()
                .min(LONGEST_STEP)
        });

        self.share = eased(self.share, share, step / FILLS_IN);
        self.opacity = eased(self.opacity, opacity, step / APPEARS_IN);

        let has_settled = self.share == share && self.opacity == opacity;
        let is_moving = !has_settled || is_there && self.shown == Working::Going;

        self.last = is_moving.then_some(now);

        if self.opacity == 0.0 {
            *self = Self::default();
        }

        is_moving
    }

    fn middle(&self, whole: f32, now: Instant) -> f32 {
        let since = self
            .since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        let turn = since.as_secs_f32() / THERE_AND_BACK.as_secs_f32();

        whole * (0.5 - 0.5 * (turn * TAU).cos())
    }
}

fn eased(from: f32, to: f32, by: f32) -> f32 {
    const NEAR_ENOUGH: f32 = 0.004;

    let left = (to - from) * (-by).exp();

    if left.abs() < NEAR_ENOUGH {
        to
    } else {
        to - left
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use vibeterm_core::Rgb;
    use vibeterm_theme::Catalog;

    use super::{Meter, Track};
    use crate::{Measure, PaneBar, Rect, Shape, Sketch, Wear, Working};

    const WITHIN: Rect = Rect {
        x: 0.0,
        y: 40.0,
        width: 800.0,
        height: 400.0,
    };
    const FRAME: Duration = Duration::from_millis(16);

    struct Shown {
        is_moving: bool,
        shapes: Vec<(Rect, f32, Rgb)>,
    }

    fn drawn(meter: &mut Meter, working: Working, now: Instant, is_still: bool) -> Shown {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = Measure::like(1.0, 8.0, 18.0);
        let track = Track::of(WITHIN, 10.0, false, &measure);

        let mut sketch = Sketch::new(&wear, &measure);

        let is_moving = meter.draw(working, &track, now, is_still, &mut sketch);

        Shown {
            is_moving,
            shapes: sketch
                .shapes
                .iter()
                .map(|shape| match shape {
                    Shape::Light { rect, tint, .. } => (*rect, tint.opacity, tint.colour),
                    _ => panic!("not a light"),
                })
                .collect(),
        }
    }

    #[test]
    fn a_share_is_filled_in_and_then_nothing_moves() {
        let mut meter = Meter::default();
        let start = Instant::now();

        assert!(drawn(&mut meter, Working::Somewhat(50), start, false).is_moving);

        let last = (1..200)
            .map(|frame| {
                drawn(
                    &mut meter,
                    Working::Somewhat(50),
                    start + frame * FRAME,
                    false,
                )
            })
            .last()
            .unwrap();

        assert!(!last.is_moving);
        assert_eq!(last.shapes[1].0.width, last.shapes[0].0.width / 2.0);
        assert!(last.shapes[1].0.y > WITHIN.y);
        assert!(last.shapes[1].0.bottom() <= WITHIN.y + 8.0);
    }

    #[test]
    fn a_line_under_the_bar_of_a_pane_leaves_as_much_above_the_name_as_below_it() {
        const EDGE: f32 = 2.0;

        for scale in [1.0, 1.5, 2.0] {
            let measure = Measure::like(scale, 8.0 * scale, (16.0 * scale).round());
            let card = Rect::new(0.0, 0.0, 800.0, 400.0);

            let bar = Rect {
                height: PaneBar::height(&measure),
                ..card
            };
            let body = Rect {
                y: bar.bottom(),
                ..card
            };

            let line = Track::of(body, 10.0, true, &measure).rect;
            let letters = &measure.plain;
            let name = letters.top_within(bar.y, bar.height) + letters.baseline - letters.capital;

            let above = name - measure.of(EDGE);
            let below = line.y - name - letters.capital;

            assert!((above - below).abs() <= scale + 1.0, "{above} {below}");
        }
    }

    #[test]
    fn work_without_a_share_moves_until_it_ends_and_leaves_nothing() {
        let mut meter = Meter::default();
        let start = Instant::now();

        for frame in 0..300 {
            let shown = drawn(&mut meter, Working::Going, start + frame * FRAME, false);

            assert!(shown.is_moving);
            assert!(shown.shapes.iter().all(|(rect, ..)| rect.right() <= 800.0));
        }

        let after: Vec<Shown> = (300..400)
            .map(|frame| drawn(&mut meter, Working::Not, start + frame * FRAME, false))
            .collect();

        assert!(after[0].is_moving);
        assert!(!after[99].is_moving);
        assert!(after[99].shapes.is_empty());
    }

    #[test]
    fn nothing_moves_where_no_motion_is_wanted() {
        let mut meter = Meter::default();

        let shown = drawn(&mut meter, Working::Going, Instant::now(), true);

        assert!(!shown.is_moving);
        assert_eq!(shown.shapes[1].0, shown.shapes[0].0);
    }
}
