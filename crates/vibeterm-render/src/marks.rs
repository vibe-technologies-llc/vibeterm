use vibeterm_core::Rgb;
use vibeterm_ui::{Design, Rect, Wear};
use vibeterm_vk::{Paint, Quad};
use vibeterm_vt::{Ended, Outcome, RowSeen};

use crate::rows::packed;

const OPAQUE: u8 = u8::MAX;
const NARROWEST: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marks {
    pub design: Design,
    pub margin: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    Drawn(Quad),
    Written { letter: char, x: f32, colour: Rgb },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Annotation {
    pub text: String,
    pub colour: Rgb,
}

impl Marks {
    pub fn sign_of(
        &self,
        seen: &RowSeen,
        beside: Rect,
        letter_width: f32,
        scale: f32,
        wear: &Wear,
    ) -> Option<Sign> {
        let of = |length: f32| (length * scale).round().max(1.0);

        if beside.width < of(NARROWEST) {
            return None;
        }

        let round = |side: f32, colour: Rgb, thick: Option<f32>| {
            let side = side.min(beside.width.floor());
            let at = beside.centered(side, side);

            Sign::Drawn(Quad {
                at: [at.x, at.y],
                size: [side, side],
                from: [thick.unwrap_or(0.0), 0.0, 0.0, 0.0],
                colour: packed(colour, OPAQUE),
                paint: if thick.is_some() {
                    Paint::Border
                } else {
                    Paint::Fill
                },
                extra: side / 2.0,
                ..Quad::default()
            })
        };
        let stroke = |width: f32, inset: f32, colour: Rgb, radius: f32| {
            let at = beside.centered(width, beside.height);

            Sign::Drawn(Quad {
                at: [at.x, beside.y + inset],
                size: [width, beside.height - 2.0 * inset],
                colour: packed(colour, OPAQUE),
                extra: radius,
                ..Quad::default()
            })
        };

        if self.design == Design::Hairline {
            return match (seen.within, seen.row.outcome()) {
                (Some(Outcome::Failed), _) => Some(stroke(of(2.0), 0.0, wear.danger, 0.0)),
                (_, Some(Outcome::WentWell)) => Some(stroke(of(2.0), of(3.0), wear.success, 0.0)),
                _ => None,
            };
        }

        let outcome = seen.row.outcome()?;

        Some(match (self.design, outcome) {
            (Design::Rail, Outcome::Running) => round(of(6.0), wear.dim, Some(of(1.5))),
            (Design::Rail, Outcome::WentWell) => round(of(6.0), wear.success, None),
            (Design::Rail, Outcome::Failed) => round(of(6.0), wear.danger, None),
            (Design::Island, Outcome::Running) => round(of(8.0), wear.off, Some(of(2.0))),
            (Design::Island, Outcome::WentWell) => round(of(8.0), wear.success, Some(of(2.0))),
            (Design::Island, Outcome::Failed) => round(of(8.0), wear.danger, None),

            (Design::Ledger, outcome) if beside.width >= letter_width => {
                let (letter, colour) = match outcome {
                    Outcome::Running => ('▸', wear.dim),
                    Outcome::WentWell => ('✓', wear.success),
                    Outcome::Failed => ('✗', wear.danger),
                };

                Sign::Written {
                    letter,
                    x: beside.centered(letter_width, beside.height).x,
                    colour,
                }
            }

            (_, outcome) => {
                let colour = match outcome {
                    Outcome::Running => wear.off,
                    Outcome::WentWell => wear.success,
                    Outcome::Failed => wear.danger,
                };

                stroke(of(3.0), of(2.0), colour, of(3.0) / 2.0)
            }
        })
    }

    pub fn annotation_of(&self, seen: &RowSeen, wear: &Wear) -> Option<Annotation> {
        let Ended { code, tenths } = seen.row.ended()?;
        let took = spoken(tenths);

        match (self.design, code) {
            (Design::Beside | Design::Ledger, code) if code != 0 => Some(Annotation {
                text: format!("exit {code}  {took}"),
                colour: wear.danger,
            }),
            (Design::Ledger, _) => Some(Annotation {
                text: took,
                colour: wear.dim,
            }),
            _ => None,
        }
    }
}

fn spoken(tenths: u32) -> String {
    let seconds = tenths / 10;

    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds}.{}s", tenths % 10),
        (0, minutes, seconds) => format!("{minutes}m {seconds}s"),
        (hours, minutes, _) => format!("{hours}h {minutes}m"),
    }
}

#[cfg(test)]
mod tests {
    use super::spoken;

    #[test]
    fn how_long_a_command_took_is_said_in_a_few_letters() {
        assert_eq!(spoken(0), "0.0s");
        assert_eq!(spoken(24), "2.4s");
        assert_eq!(spoken(1920), "3m 12s");
        assert_eq!(spoken(36_610), "1h 1m");
    }
}
