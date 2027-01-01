use std::time::{Duration, Instant};

use vibeterm_config::Bell;
use vibeterm_ui::PaneId;

const LASTS: Duration = Duration::from_millis(150);
const FROM_ONE_FLASH_TO_THE_NEXT: Duration = Duration::from_millis(334);
const FROM_ONE_SOUND_TO_THE_NEXT: Duration = Duration::from_millis(100);
const STRONGEST: f32 = 0.18;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ways {
    pub flashes: bool,
    pub sounds: bool,
}

impl Ways {
    pub const fn of(bell: Bell, can_sound: bool) -> Self {
        let (flashes, sounds) = match bell {
            Bell::Flash => (true, false),
            Bell::Sound => (false, true),
            Bell::Both => (true, true),
            Bell::None => (false, false),
        };

        Self {
            flashes: flashes || sounds && !can_sound,
            sounds: sounds && can_sound,
        }
    }
}

#[derive(Debug, Default)]
pub struct Bells {
    flash_began: Option<Instant>,
    flashing: Vec<PaneId>,
    sounded: Option<Instant>,
}

impl Bells {
    pub fn flash(&mut self, pane: PaneId, now: Instant) -> bool {
        let since = self
            .flash_began
            .map(|began| now.saturating_duration_since(began));

        if since.is_none_or(|since| since >= FROM_ONE_FLASH_TO_THE_NEXT) {
            self.flash_began = Some(now);
            self.flashing.clear();
        } else if since.is_some_and(|since| since >= LASTS) || self.flashing.contains(&pane) {
            return false;
        }

        self.flashing.push(pane);
        true
    }

    pub fn flash_of(&self, pane: PaneId) -> Option<Instant> {
        self.flash_began.filter(|_| self.flashing.contains(&pane))
    }

    pub fn sound(&mut self, now: Instant) -> bool {
        let is_too_soon = self.sounded.is_some_and(|sounded| {
            now.saturating_duration_since(sounded) < FROM_ONE_SOUND_TO_THE_NEXT
        });

        if is_too_soon {
            return false;
        }

        self.sounded = Some(now);
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wash {
    pub strength: f32,
    pub changes_at: Instant,
}

pub fn wash(began: Instant, now: Instant, is_still: bool) -> Option<Wash> {
    let since = now.saturating_duration_since(began);

    if since >= LASTS {
        return None;
    }

    Some(if is_still {
        Wash {
            strength: STRONGEST,
            changes_at: began + LASTS,
        }
    } else {
        Wash {
            strength: STRONGEST * (1.0 - since.div_duration_f32(LASTS)),
            changes_at: now,
        }
    })
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use vibeterm_config::Bell;
    use vibeterm_ui::PaneId;

    use super::{
        Bells, FROM_ONE_FLASH_TO_THE_NEXT, FROM_ONE_SOUND_TO_THE_NEXT, LASTS, STRONGEST, Ways, wash,
    };

    const A_MOMENT: Duration = Duration::from_millis(1);

    #[test]
    fn a_bell_rung_during_a_flash_does_not_begin_it_again() {
        let start = Instant::now();
        let pane = PaneId::another();

        let mut bells = Bells::default();

        assert!(bells.flash(pane, start));
        assert!(!bells.flash(pane, start + LASTS / 2));
        assert!(!bells.flash(pane, start + LASTS + A_MOMENT));
        assert_eq!(bells.flash_of(pane), Some(start));
    }

    #[test]
    fn bells_without_end_flash_at_most_three_times_a_second() {
        let start = Instant::now();
        let panes = [PaneId::another(), PaneId::another()];

        let mut bells = Bells::default();
        let mut began = Vec::new();

        for millisecond in 0..1000 {
            let pane = panes[millisecond % panes.len()];

            bells.flash(pane, start + A_MOMENT * millisecond as u32);
            began.extend(bells.flash_of(panes[0]));
        }

        began.dedup();

        assert_eq!(began.len(), 3);
    }

    #[test]
    fn a_bell_after_the_rest_flashes_anew() {
        let start = Instant::now();
        let later = start + FROM_ONE_FLASH_TO_THE_NEXT;
        let first = PaneId::another();
        let second = PaneId::another();

        let mut bells = Bells::default();

        assert!(bells.flash(first, start));
        assert!(bells.flash(second, later));
        assert_eq!(bells.flash_of(second), Some(later));
        assert_eq!(bells.flash_of(first), None);
    }

    #[test]
    fn panes_that_ring_together_flash_together() {
        let start = Instant::now();
        let first = PaneId::another();
        let second = PaneId::another();

        let mut bells = Bells::default();

        assert!(bells.flash(first, start));
        assert!(bells.flash(second, start + A_MOMENT));
        assert_eq!(bells.flash_of(first), Some(start));
        assert_eq!(bells.flash_of(second), Some(start));
    }

    #[test]
    fn a_sound_is_asked_for_once_in_a_while() {
        let start = Instant::now();

        let mut bells = Bells::default();

        assert!(bells.sound(start));
        assert!(!bells.sound(start + FROM_ONE_SOUND_TO_THE_NEXT - A_MOMENT));
        assert!(bells.sound(start + FROM_ONE_SOUND_TO_THE_NEXT));
    }

    #[test]
    fn a_flash_is_strongest_at_once_and_then_gone() {
        let start = Instant::now();
        let halfway = start + LASTS / 2;

        let first = wash(start, start, false).unwrap();
        let faded = wash(start, halfway, false).unwrap();

        assert_eq!(first.strength, STRONGEST);
        assert_eq!(faded.strength, STRONGEST / 2.0);
        assert_eq!(faded.changes_at, halfway);
        assert_eq!(wash(start, start + LASTS, false), None);
    }

    #[test]
    fn a_still_flash_is_flat_and_asks_to_be_woken_only_to_go() {
        let start = Instant::now();

        let halfway = wash(start, start + LASTS / 2, true).unwrap();

        assert_eq!(halfway.strength, STRONGEST);
        assert_eq!(halfway.changes_at, start + LASTS);
        assert_eq!(wash(start, start + LASTS, true), None);
    }

    #[test]
    fn a_sound_the_compositor_cannot_make_is_a_flash() {
        let only = |flashes, sounds| Ways { flashes, sounds };

        assert_eq!(Ways::of(Bell::Flash, true), only(true, false));
        assert_eq!(Ways::of(Bell::Sound, true), only(false, true));
        assert_eq!(Ways::of(Bell::Sound, false), only(true, false));
        assert_eq!(Ways::of(Bell::Both, true), only(true, true));
        assert_eq!(Ways::of(Bell::Both, false), only(true, false));
        assert_eq!(Ways::of(Bell::None, false), only(false, false));
    }
}
