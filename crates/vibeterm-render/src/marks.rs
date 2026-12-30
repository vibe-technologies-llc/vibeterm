use vibeterm_core::Rgb;
use vibeterm_ui::{Rect, Wear};
use vibeterm_vk::Quad;
use vibeterm_vt::{Ended, Outcome, RowSeen};

use crate::rows::packed;

const OPAQUE: u8 = u8::MAX;
const NARROWEST: f32 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Marks {
    pub margin: f32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Annotation {
    pub text: String,
    pub colour: Rgb,
}

impl Marks {
    pub fn sign_of(&self, seen: &RowSeen, beside: Rect, scale: f32, wear: &Wear) -> Option<Quad> {
        const WIDE: f32 = 3.0;
        const INSET: f32 = 2.0;

        let of = |length: f32| (length * scale).round().max(1.0);

        if beside.width < of(NARROWEST) {
            return None;
        }

        let colour = match seen.row.outcome()? {
            Outcome::Running => wear.off,
            Outcome::WentWell => wear.success,
            Outcome::Failed => wear.danger,
        };
        let at = beside.centered(of(WIDE), beside.height);

        Some(Quad {
            at: [at.x, beside.y + of(INSET)],
            size: [of(WIDE), beside.height - 2.0 * of(INSET)],
            colour: packed(colour, OPAQUE),
            extra: of(WIDE) / 2.0,
            ..Quad::default()
        })
    }

    pub fn annotation_of(&self, seen: &RowSeen, wear: &Wear) -> Option<Annotation> {
        let Ended { code, tenths } = seen.row.ended().filter(|ended| ended.code != 0)?;

        Some(Annotation {
            text: format!("exit {code}  {}", spoken(tenths)),
            colour: wear.danger,
        })
    }
}

pub fn spoken(tenths: u32) -> String {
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
