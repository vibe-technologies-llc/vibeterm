use std::{
    f32::consts::TAU,
    hash::Hash,
    time::{Duration, Instant},
};

use crate::{Measure, Moving, Rect, Shape, Sketch, Tint, Working, sketch::named};

const THICK: f32 = 3.0;
const THERE_AND_BACK: Duration = Duration::from_millis(2400);
const APPEARS_IN: f32 = 0.08;
const FILLS_IN: f32 = 0.12;
const LONGEST_STEP: f32 = 0.05;
const FIRST_STEP: f32 = 0.016;
const FAINT_TRACK: f32 = 0.24;
const GOES_ABOUT: f32 = 0.26;
const STILL_AND_GOING: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Track {
    pub rect: Rect,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Meter {
    shown: Working,
    tint: Option<Tint>,
    since: Option<Instant>,
    last: Option<Instant>,
    share: f32,
    opacity: f32,
}

impl Track {
    pub fn over_a_pane(body: Rect, aside: f32, is_under_a_bar: bool, measure: &Measure) -> Self {
        let under = measure.of(if is_under_a_bar { -THICK } else { THICK });

        Self::along(
            (body.x + aside, body.right() - aside),
            body.y + under,
            measure,
        )
    }

    pub(crate) fn within_a_tab(tab: Rect, (left, right): (f32, f32), measure: &Measure) -> Self {
        const OVER_THE_FOOT: f32 = 4.0;
        const HANGS_BY: f32 = 0.4;

        let letters = &measure.plain;
        let hangs_to = letters.top_within(tab.y, tab.height)
            + letters.baseline
            + (letters.capital * HANGS_BY).round();
        let track = Self::along((left, right), 0.0, measure);
        let lowest = tab.bottom() - track.rect.height;

        let y = (lowest - measure.of(OVER_THE_FOOT))
            .max(hangs_to)
            .min(lowest)
            .round();

        Self {
            rect: Rect { y, ..track.rect },
            ..track
        }
    }

    pub(crate) fn beginning_at(self, left: f32) -> Self {
        let width = (self.rect.right() - left).max(0.0);

        Self {
            rect: Rect {
                x: left,
                width,
                ..self.rect
            },
            ..self
        }
    }

    fn along((left, right): (f32, f32), y: f32, measure: &Measure) -> Self {
        let height = measure.of(THICK).max(THICK).round();

        Self {
            rect: Rect::new(left, y, (right - left).max(0.0), height),
            radius: height / 2.0,
        }
    }

    fn filled(&self, share: f32) -> Rect {
        let width = (self.rect.width * share)
            .round()
            .max(self.rect.height)
            .min(self.rect.width);

        Rect { width, ..self.rect }
    }

    fn lit(&self, rect: Rect, tint: Tint) -> Shape {
        Shape::Fill {
            rect,
            tint,
            radius: self.radius,
        }
    }
}

impl Meter {
    pub(crate) fn drawn(&self, track: &Track, now: Instant, is_still: bool) -> Option<[Shape; 2]> {
        let tint = self.tint.filter(|_| self.opacity > 0.0)?;
        let tint = |opacity: f32| tint.faded(self.opacity * opacity);

        Some([
            track.lit(track.rect, tint(FAINT_TRACK)),
            match (self.shown, is_still) {
                (Working::Going, true) => track.lit(track.rect, tint(STILL_AND_GOING)),
                (Working::Going, false) => track.lit(self.about(track, now), tint(1.0)),
                _ => track.lit(track.filled(self.share), tint(1.0)),
            },
        ])
    }

    pub(crate) fn go_on(
        &mut self,
        working: Working,
        tint: Tint,
        now: Instant,
        is_still: bool,
    ) -> bool {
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
            self.tint = Some(tint);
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

    fn about(&self, track: &Track, now: Instant) -> Rect {
        let since = self
            .since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        let turn = since.as_secs_f32() / THERE_AND_BACK.as_secs_f32();

        let part = track.filled(GOES_ABOUT);
        let room = track.rect.width - part.width;

        part.moved(room * (0.5 - 0.5 * (turn * TAU).cos()), 0.0)
    }
}

pub(crate) fn draw_work(who: impl Hash, working: Working, track: Track, on: &mut Sketch<'_>) {
    let colour = match working {
        Working::Failed => on.wear.danger,
        Working::Paused(_) | Working::Waiting => on.wear.warning,
        _ => on.wear.accent,
    };

    on.moving(Moving::Work {
        who: named(who),
        track,
        working,
        tint: Tint::solid(colour),
    });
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

    use super::{Meter, Track};
    use crate::{Measure, PaneBar, Rect, Shape, Tint, Working};

    const TAB: Rect = Rect::new(9.0, 6.0, 230.0, 32.0);
    const FRAME: Duration = Duration::from_millis(16);
    const TINT: Tint = Tint::solid(Rgb::new(200, 0, 90));

    struct Shown {
        is_moving: bool,
        rects: Vec<Rect>,
    }

    fn track() -> Track {
        Track::within_a_tab(TAB, (42.0, 229.0), &Measure::like(1.0, 8.0, 17.0))
    }

    fn drawn(meter: &mut Meter, working: Working, now: Instant, is_still: bool) -> Shown {
        let is_moving = meter.go_on(working, TINT, now, is_still);

        Shown {
            is_moving,
            rects: meter
                .drawn(&track(), now, is_still)
                .into_iter()
                .flatten()
                .map(|shape| match shape {
                    Shape::Fill { rect, .. } => rect,
                    _ => panic!("not a fill"),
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
        assert_eq!(last.rects[1].width, (last.rects[0].width / 2.0).round());
    }

    #[test]
    fn a_line_has_round_ends_however_little_is_filled() {
        for scale in [0.75, 1.0, 1.25, 1.5, 2.0] {
            let measure = Measure::like(scale, 8.0, 17.0);
            let track = Track::within_a_tab(TAB, (42.0, 229.0), &measure);

            assert!(track.rect.height >= 3.0);
            assert_eq!(track.radius, track.rect.height / 2.0);
            assert_eq!(track.filled(0.0).width, track.rect.height);
            assert_eq!(track.filled(1.0), track.rect);
        }
    }

    #[test]
    fn a_line_lies_within_its_tab_and_under_the_letters_of_its_name() {
        for (scale, letters) in [(1.0, 17.0), (1.5, 25.0), (2.0, 34.0), (1.0, 30.0)] {
            let measure = Measure::like(scale, 8.0, letters);
            let tab = Rect {
                height: (32.0 * scale).max(letters + 4.0 * scale),
                ..TAB
            };

            let line = Track::within_a_tab(tab, (42.0, 229.0), &measure).rect;
            let plain = &measure.plain;
            let written_on = plain.top_within(tab.y, tab.height) + plain.baseline;

            assert!(line.y > written_on, "{scale} {letters}");
            assert!(line.bottom() <= tab.bottom(), "{scale} {letters}");
        }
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

            let line = Track::over_a_pane(body, 10.0, true, &measure).rect;
            let letters = &measure.plain;
            let name = letters.top_within(bar.y, bar.height) + letters.baseline - letters.capital;

            let above = name - measure.of(EDGE);
            let below = line.y - name - letters.capital;

            assert!((above - below).abs() <= scale + 1.0, "{above} {below}");
        }
    }

    #[test]
    fn work_without_a_share_moves_within_its_track_until_it_ends_and_leaves_nothing() {
        let mut meter = Meter::default();
        let start = Instant::now();
        let whole = track().rect;

        for frame in 0..300 {
            let shown = drawn(&mut meter, Working::Going, start + frame * FRAME, false);

            assert!(shown.is_moving);
            assert!(
                shown
                    .rects
                    .iter()
                    .all(|rect| rect.x >= whole.x && rect.right() <= whole.right() + 0.01)
            );
        }

        let after: Vec<Shown> = (300..400)
            .map(|frame| drawn(&mut meter, Working::Not, start + frame * FRAME, false))
            .collect();

        assert!(after[0].is_moving);
        assert!(!after[99].is_moving);
        assert!(after[99].rects.is_empty());
    }

    #[test]
    fn nothing_moves_where_no_motion_is_wanted() {
        let mut meter = Meter::default();

        let shown = drawn(&mut meter, Working::Going, Instant::now(), true);

        assert!(!shown.is_moving);
        assert_eq!(shown.rects[1], shown.rects[0]);
    }
}
