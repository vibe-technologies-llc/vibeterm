use std::time::Duration;

use crate::error::Error;

const MOST_REBUILDS: u32 = 5;
const BEFORE_ANOTHER_DEVICE: Duration = Duration::from_millis(200);
const FIRST_WAIT: Duration = Duration::from_millis(50);
const LONGEST_WAIT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    ShortOfMemory,
    DeviceLost,
    Other,
}

impl Fault {
    pub fn of(error: &Error) -> Self {
        let (Error::Vulkan(error) | Error::Render(vibeterm_render::Error::Vulkan(error))) = error
        else {
            return Self::Other;
        };

        if error.is_mended_by_a_new_device() {
            Self::DeviceLost
        } else if error.costs_a_frame() {
            Self::ShortOfMemory
        } else {
            Self::Other
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    GoOn,
    PassOver(Duration),
    BuildAnew(Duration),
    GiveUp,
}

#[derive(Debug, Default)]
pub struct Mending {
    has_drawn: bool,
    rebuilds: u32,
    waits: u32,
}

impl Mending {
    pub fn went_well(&mut self) -> Step {
        self.has_drawn = true;
        self.rebuilds = 0;
        self.waits = 0;
        Step::GoOn
    }

    pub fn wait_longer(&mut self) -> Duration {
        let factor = 1u32.checked_shl(self.waits).unwrap_or(u32::MAX);
        let wait = FIRST_WAIT.saturating_mul(factor).min(LONGEST_WAIT);

        self.waits = self.waits.saturating_add(1);
        wait
    }

    pub fn after(&mut self, fault: Fault) -> Step {
        match fault {
            Fault::ShortOfMemory if self.has_drawn => Step::PassOver(self.wait_longer()),

            Fault::ShortOfMemory | Fault::DeviceLost if self.rebuilds < MOST_REBUILDS => {
                let wait = BEFORE_ANOTHER_DEVICE * self.rebuilds;

                self.rebuilds += 1;
                Step::BuildAnew(wait)
            }

            Fault::ShortOfMemory | Fault::DeviceLost | Fault::Other => Step::GiveUp,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        BEFORE_ANOTHER_DEVICE, FIRST_WAIT, Fault, LONGEST_WAIT, MOST_REBUILDS, Mending, Step,
    };
    use crate::error::Error;

    #[test]
    fn a_lost_device_is_built_anew_and_given_up_after_so_many() {
        let mut mending = Mending::default();

        for tried in 0..MOST_REBUILDS {
            assert_eq!(
                mending.after(Fault::DeviceLost),
                Step::BuildAnew(BEFORE_ANOTHER_DEVICE * tried)
            );
        }

        assert_eq!(mending.after(Fault::DeviceLost), Step::GiveUp);
    }

    #[test]
    fn a_window_that_never_drew_for_want_of_memory_is_given_up_too() {
        let mut mending = Mending::default();

        for tried in 0..MOST_REBUILDS {
            assert_eq!(
                mending.after(Fault::ShortOfMemory),
                Step::BuildAnew(BEFORE_ANOTHER_DEVICE * tried)
            );
        }

        assert_eq!(mending.after(Fault::ShortOfMemory), Step::GiveUp);
    }

    #[test]
    fn a_frame_that_went_well_forgets_the_count() {
        let mut mending = Mending::default();

        mending.went_well();

        for _ in 0..MOST_REBUILDS - 1 {
            assert!(matches!(
                mending.after(Fault::DeviceLost),
                Step::BuildAnew(_)
            ));
        }

        assert_eq!(
            mending.after(Fault::ShortOfMemory),
            Step::PassOver(FIRST_WAIT)
        );
        assert_eq!(mending.went_well(), Step::GoOn);
        assert_eq!(
            mending.after(Fault::DeviceLost),
            Step::BuildAnew(Duration::ZERO)
        );
        assert_eq!(
            mending.after(Fault::ShortOfMemory),
            Step::PassOver(FIRST_WAIT)
        );
    }

    #[test]
    fn want_of_memory_never_gives_up_and_waits_longer_each_time_to_a_bound() {
        let mut mending = Mending::default();

        mending.went_well();

        let expected = [
            Duration::from_millis(50),
            Duration::from_millis(100),
            Duration::from_millis(200),
            Duration::from_millis(400),
            Duration::from_millis(800),
            LONGEST_WAIT,
            LONGEST_WAIT,
        ];

        for wait in expected {
            assert_eq!(mending.after(Fault::ShortOfMemory), Step::PassOver(wait));
        }

        for _ in 0..100 {
            assert_eq!(
                mending.after(Fault::ShortOfMemory),
                Step::PassOver(LONGEST_WAIT)
            );
        }
    }

    #[test]
    fn a_frame_no_image_was_free_for_only_waits_even_before_the_window_drew() {
        let mut mending = Mending::default();

        for _ in 0..MOST_REBUILDS * 2 {
            assert!(mending.wait_longer() <= LONGEST_WAIT);
        }

        assert_eq!(mending.wait_longer(), LONGEST_WAIT);
        assert_eq!(mending.went_well(), Step::GoOn);
        assert_eq!(mending.wait_longer(), FIRST_WAIT);
        assert_eq!(
            mending.after(Fault::DeviceLost),
            Step::BuildAnew(Duration::ZERO)
        );
    }

    #[test]
    fn any_other_error_gives_up_at_once() {
        let mut mending = Mending::default();

        assert_eq!(mending.after(Fault::Other), Step::GiveUp);
        assert_eq!(
            Fault::of(&Error::Vulkan(vibeterm_vk::Error::DeviceLost)),
            Fault::DeviceLost
        );
        assert_eq!(
            Fault::of(&Error::Render(vibeterm_render::Error::Vulkan(
                vibeterm_vk::Error::NoMemoryType
            ))),
            Fault::ShortOfMemory
        );
        assert_eq!(
            Fault::of(&Error::Vulkan(vibeterm_vk::Error::SurfaceGone)),
            Fault::Other
        );
        assert_eq!(Fault::of(&Error::NoHome), Fault::Other);
    }
}
