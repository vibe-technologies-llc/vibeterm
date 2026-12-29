use std::time::Instant;

use super::Terminal;

const SLOWS_IN: f64 = 0.32;
const HALF_A_PIXEL: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Coast {
    lines: f64,
    beyond: f64,
    began: Instant,
}

impl Coast {
    fn left_at(&self, now: Instant) -> f64 {
        let since = now.saturating_duration_since(self.began).as_secs_f64();
        let left = self.lines * (-since / SLOWS_IN).exp() - self.beyond;

        if self.lines > 0.0 {
            left.max(0.0)
        } else {
            left.min(0.0)
        }
    }
}

impl Terminal {
    pub fn coast(&mut self, lines_a_second: f32, now: Instant) {
        if self.is_alternate {
            return;
        }

        self.halt(now);

        let lines = f64::from(lines_a_second) * SLOWS_IN;
        let from = self.lines_up();

        self.put_at(from + lines);

        let went = self.lines_up() - from;

        self.coast = Some(Coast {
            lines,
            beyond: lines - went,
            began: now,
        });
    }

    pub fn halt(&mut self, now: Instant) {
        if let Some(coast) = self.coast.take() {
            self.put_at(self.lines_up() - coast.left_at(now));
        }
    }

    pub(super) fn left_to_coast(&mut self, now: Option<Instant>) -> f64 {
        let height = f64::from(self.settings.cell.height.get());
        let left = self
            .coast
            .zip(now)
            .filter(|_| !self.is_alternate)
            .map(|(coast, now)| coast.left_at(now))
            .filter(|left| left.abs() * height > HALF_A_PIXEL);

        if left.is_none() {
            self.coast = None;
        }

        left.unwrap_or_default()
    }
}
