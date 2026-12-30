use std::time::{Duration, Instant};

use vibeterm_config::ScrollbarShown;

use crate::{Along, Entrance, Glider, Measure, Moving, PaneId, Rect, Sketch, Tint};

const REACH: f32 = 10.0;
const LEAST: f32 = 24.0;
const NARROWEST_MARGIN: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct Position<'a> {
    pub first_line: u64,
    pub lines_above: f32,
    pub lines_kept: usize,
    pub rows: usize,
    pub failed: &'a [f32],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrollbar {
    pub within: Rect,
    pub is_pointed: bool,
    pub shown: ScrollbarShown,
    pane: PaneId,
    is_beside_the_text: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stirred {
    seen: Option<(u64, f32)>,
    until: Option<Instant>,
}

impl Stirred {
    pub fn until(&mut self, at: &Position<'_>, now: Instant) -> Option<Instant> {
        const STAYS: Duration = Duration::from_millis(1100);

        let (first, above) = self
            .seen
            .replace((at.first_line, at.lines_above))
            .unwrap_or((at.first_line, at.lines_above));

        let is_scrolled = first != at.first_line && (above > 0.0 || at.lines_above > 0.0);

        if is_scrolled {
            self.until = Some(now + STAYS);
        }

        self.until = self.until.filter(|until| *until > now);
        self.until
    }
}

impl Scrollbar {
    pub fn of(pane: PaneId, body: Rect, margin: f32, measure: &Measure) -> Self {
        let width = measure.of(REACH);

        Self {
            within: Rect {
                x: body.right() - width,
                width,
                ..body
            },
            is_pointed: false,
            shown: ScrollbarShown::default(),
            pane,
            is_beside_the_text: margin >= measure.of(NARROWEST_MARGIN),
        }
    }

    pub fn is_at(&self, x: f32, y: f32) -> bool {
        self.shown != ScrollbarShown::Never && self.is_beside_the_text && self.within.holds(x, y)
    }

    pub fn lines_above_at(&self, y: f32, lines_kept: usize, rows: usize) -> usize {
        let whole = (lines_kept + rows) as f32;
        let share = ((y - self.within.y) / self.within.height).clamp(0.0, 1.0);

        let first = (share * whole - rows as f32 / 2.0).max(0.0) as usize;

        lines_kept.saturating_sub(first)
    }

    pub fn draw(
        &self,
        at: &Position<'_>,
        stirred: &mut Stirred,
        now: Instant,
        on: &mut Sketch<'_>,
    ) -> Option<Instant> {
        let until = stirred.until(at, now);
        let has_nothing_to_say =
            at.lines_kept == 0 || !self.is_beside_the_text && at.lines_above <= 0.0;

        match self.shown {
            _ if has_nothing_to_say => None,
            ScrollbarShown::Never => None,

            ScrollbarShown::Always => {
                self.draw_it(at, on);
                None
            }

            ScrollbarShown::AutoHide => {
                if self.is_pointed || until.is_some() {
                    on.enter(Entrance::Scrollbar(self.pane), (0.0, 0.0));
                    self.draw_it(at, on);
                    on.entered();
                }

                until
            }
        }
    }

    fn draw_it(&self, at: &Position<'_>, on: &mut Sketch<'_>) {
        let width = on.of(if self.is_pointed { 7.0 } else { 4.0 }).max(1.0);
        let right = self.within.right() - on.of(2.0);
        let whole = (at.lines_kept + at.rows) as f32;
        let height = (self.within.height * at.rows as f32 / whole)
            .max(on.of(LEAST))
            .min(self.within.height);

        let share = 1.0 - at.lines_above / at.lines_kept as f32;
        let top = self.within.y + (self.within.height - height) * share;

        on.moving(Moving::Gliding {
            who: Glider::Scrollbar(self.pane),
            along: Along::Across,
            rect: Rect::new(right - width, top.round(), width, height.round()),
            tint: Tint::solid(on.wear.text).faded(if self.is_pointed { 0.55 } else { 0.3 }),
            radius: width / 2.0,
            is_held: false,
        });

        let tick = on.of(4.0);
        let tall = on.of(2.0).max(1.0);

        for place in at.failed {
            let top = self.within.y + (self.within.height - tall) * place;

            on.fill(
                Rect::new(right - tick, top.round(), tick, tall),
                on.wear.danger,
                0.0,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use vibeterm_config::ScrollbarShown;
    use vibeterm_theme::Catalog;

    use super::{Position, Scrollbar, Stirred};
    use crate::{Measure, PaneId, Rect, Sketch, Wear};

    #[test]
    fn a_bar_hides_until_the_scrollback_is_scrolled_and_again_a_moment_after() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = Measure::like(1.0, 8.0, 18.0);
        let mut bar = Scrollbar::of(
            PaneId::another(),
            Rect::new(0.0, 36.0, 800.0, 400.0),
            8.0,
            &measure,
        );
        let mut stirred = Stirred::default();
        let start = Instant::now();

        let mut is_drawn = |bar: &Scrollbar, first_line, lines_above, after: u64| {
            let at = Position {
                first_line,
                lines_above,
                lines_kept: 100,
                rows: 20,
                failed: &[],
            };
            let mut sketch = Sketch::new(&wear, &measure);
            let now = start + Duration::from_millis(after);

            let wakes_at = bar.draw(&at, &mut stirred, now, &mut sketch);

            assert!(wakes_at.is_none_or(|at| at > now));
            (!sketch.shapes.is_empty(), wakes_at.is_some())
        };

        assert_eq!(is_drawn(&bar, 100, 0.0, 0), (false, false));
        assert_eq!(is_drawn(&bar, 140, 0.0, 10), (false, false));
        assert_eq!(is_drawn(&bar, 135, 5.0, 20), (true, true));
        assert_eq!(is_drawn(&bar, 135, 30.0, 900), (true, true));
        assert_eq!(is_drawn(&bar, 135, 31.0, 1200), (false, false));

        bar.is_pointed = true;

        assert_eq!(is_drawn(&bar, 135, 31.0, 1300), (true, false));

        bar.is_pointed = false;
        bar.shown = ScrollbarShown::Always;

        assert_eq!(is_drawn(&bar, 135, 31.0, 1400), (true, false));

        bar.shown = ScrollbarShown::Never;

        assert_eq!(is_drawn(&bar, 120, 46.0, 1500), (false, false));
        assert!(!bar.is_at(795.0, 100.0));
    }

    #[test]
    fn a_press_on_the_bar_goes_to_that_part_of_the_scrollback() {
        let body = Rect::new(0.0, 36.0, 800.0, 400.0);
        let measure = Measure::like(1.0, 8.0, 18.0);

        let pane = PaneId::another();
        let bar = Scrollbar::of(pane, body, 8.0, &measure);

        assert!(bar.is_at(795.0, 100.0));
        assert!(!bar.is_at(700.0, 100.0));
        assert_eq!(bar.lines_above_at(36.0, 1000, 20), 1000);
        assert_eq!(bar.lines_above_at(436.0, 1000, 20), 0);
        assert!((480..=520).contains(&bar.lines_above_at(236.0, 1000, 20)));
        assert!(!Scrollbar::of(pane, body, 0.0, &measure).is_at(795.0, 100.0));
    }
}
