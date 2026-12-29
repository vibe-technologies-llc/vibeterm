use vibeterm_config::Design;

use crate::{Along, Glider, Measure, Moving, PaneId, Rect, Sketch, Tint};

const REACH: f32 = 10.0;
const LEAST: f32 = 24.0;
const NARROWEST_MARGIN: f32 = 6.0;

#[derive(Clone, Copy, Debug)]
pub struct Position<'a> {
    pub lines_above: f32,
    pub lines_kept: usize,
    pub rows: usize,
    pub failed: &'a [f32],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrollbar {
    pub within: Rect,
    pub is_pointed: bool,
    pane: PaneId,
    design: Design,
    is_beside_the_text: bool,
}

impl Scrollbar {
    pub fn of(pane: PaneId, design: Design, body: Rect, margin: f32, measure: &Measure) -> Self {
        let width = measure.of(REACH);

        Self {
            within: Rect {
                x: body.right() - width,
                width,
                ..body
            },
            is_pointed: false,
            pane,
            design,
            is_beside_the_text: margin >= measure.of(NARROWEST_MARGIN),
        }
    }

    pub fn is_at(&self, x: f32, y: f32) -> bool {
        self.is_beside_the_text && self.within.holds(x, y)
    }

    pub fn lines_above_at(&self, y: f32, lines_kept: usize, rows: usize) -> usize {
        let whole = (lines_kept + rows) as f32;
        let share = ((y - self.within.y) / self.within.height).clamp(0.0, 1.0);

        let first = (share * whole - rows as f32 / 2.0).max(0.0) as usize;

        lines_kept.saturating_sub(first)
    }

    pub fn draw(&self, at: &Position<'_>, on: &mut Sketch<'_>) {
        if at.lines_kept == 0 || !self.is_beside_the_text && at.lines_above <= 0.0 {
            return;
        }

        let (width, wide, aside, opacity) = match self.design {
            Design::Hairline => (2.0, 5.0, 0.0, 0.5),
            Design::Ledger => (5.0, 9.0, 0.0, 0.3),
            _ => (4.0, 7.0, 2.0, 0.3),
        };
        let tick = match self.design {
            Design::Hairline => 5.0,
            Design::Ledger => 9.0,
            _ => 4.0,
        };
        let is_round = !matches!(self.design, Design::Hairline | Design::Ledger);

        let width = on.of(if self.is_pointed { wide } else { width }).max(1.0);
        let right = self.within.right() - on.of(aside);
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
            tint: Tint::solid(on.wear.text).faded(if self.is_pointed { 0.55 } else { opacity }),
            radius: if is_round { width / 2.0 } else { 0.0 },
            lifted: None,
            is_held: false,
        });

        let tick = on.of(tick);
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
    use vibeterm_config::Design;

    use super::Scrollbar;
    use crate::{Measure, PaneId, Rect};

    #[test]
    fn a_press_on_the_bar_goes_to_that_part_of_the_scrollback() {
        let body = Rect::new(0.0, 36.0, 800.0, 400.0);
        let measure = Measure::like(1.0, 8.0, 18.0);

        let pane = PaneId::another();
        let bar = Scrollbar::of(pane, Design::Beside, body, 8.0, &measure);

        assert!(bar.is_at(795.0, 100.0));
        assert!(!bar.is_at(700.0, 100.0));
        assert_eq!(bar.lines_above_at(36.0, 1000, 20), 1000);
        assert_eq!(bar.lines_above_at(436.0, 1000, 20), 0);
        assert!((480..=520).contains(&bar.lines_above_at(236.0, 1000, 20)));
        assert!(!Scrollbar::of(pane, Design::Beside, body, 0.0, &measure).is_at(795.0, 100.0));
    }
}
