use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};
use vibeterm_core::Rgb;
use vibeterm_font::Typeface;
use vibeterm_ui::{Measure, Rect, Shape, TabId, Wear};
use vibeterm_vt::LinkSeen;
use vibeterm_wayland::Shown;

use crate::shell::Shell;

const BLINK: Duration = Duration::from_millis(530);
const BLINKS_FOR: Duration = Duration::from_secs(10);

#[derive(Clone, Debug)]
pub struct Writing {
    pub serial: u64,
    pub typeface: Typeface,
    pub pixels: f32,
    pub scale: f32,
}

#[derive(Clone)]
pub struct OnScreen {
    pub shell: Arc<Shell>,
    pub on: Rect,
    pub within: Rect,
    pub composing: String,
    pub pointed: Option<LinkSeen>,
}

#[derive(Clone)]
pub struct Frame {
    pub size: (u32, u32),
    pub shown: Shown,
    pub window: Rect,
    pub radius: f32,
    pub shadow: f32,
    pub opacity: f32,
    pub wear: Wear,
    pub measure: Measure,
    pub selection: Rgb,
    pub writing: Writing,
    pub screen: Option<OnScreen>,
    pub is_focused: bool,
    pub shapes: Vec<Shape>,
}

#[derive(Clone)]
pub struct Turn {
    pub frame: Arc<Frame>,
    pub struck: Instant,
}

struct Staged {
    frame: Option<Arc<Frame>>,
    has_changed: bool,
    is_owed: bool,
    is_seen: bool,
    is_over: bool,
    struck: Instant,
}

pub struct Stage {
    staged: Mutex<Staged>,
    called: Condvar,
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            staged: Mutex::new(Staged {
                frame: None,
                has_changed: false,
                is_owed: false,
                is_seen: true,
                is_over: false,
                struck: Instant::now(),
            }),
            called: Condvar::new(),
        }
    }
}

impl Stage {
    pub fn show(&self, frame: Frame, at_once: bool) {
        let mut staged = self.staged.lock();

        staged.frame = Some(Arc::new(frame));
        staged.has_changed = true;
        staged.is_owed |= at_once;
        self.called.notify_one();
    }

    pub fn touched(&self, tab: TabId) {
        let mut staged = self.staged.lock();
        let is_shown = staged
            .frame
            .as_ref()
            .and_then(|frame| frame.screen.as_ref())
            .is_some_and(|screen| screen.shell.tab == tab);

        if is_shown {
            staged.has_changed = true;
            self.called.notify_one();
        }
    }

    pub fn struck(&self) {
        let mut staged = self.staged.lock();
        let was_still = staged.struck.elapsed() > BLINK;

        staged.struck = Instant::now();
        staged.is_owed = true;

        if was_still {
            staged.has_changed = true;
            self.called.notify_one();
        }
    }

    pub fn seen(&self) {
        self.staged.lock().is_seen = true;
        self.called.notify_one();
    }

    pub fn draw_again(&self) {
        let mut staged = self.staged.lock();

        staged.has_changed = true;
        staged.is_owed = true;
        self.called.notify_one();
    }

    pub fn end(&self) {
        self.staged.lock().is_over = true;
        self.called.notify_one();
    }

    pub fn next(&self, blinks_at: Option<Instant>) -> Option<Turn> {
        let mut staged = self.staged.lock();

        loop {
            if staged.is_over {
                return None;
            }

            let is_due = blinks_at.is_some_and(|due| due <= Instant::now());
            let may_draw = staged.is_seen || staged.is_owed;

            if (staged.has_changed || is_due)
                && may_draw
                && let Some(frame) = staged.frame.clone()
            {
                staged.has_changed = false;
                staged.is_owed = false;
                staged.is_seen = false;

                return Some(Turn {
                    frame,
                    struck: staged.struck,
                });
            }

            match blinks_at.filter(|_| staged.is_seen) {
                Some(due) => {
                    self.called.wait_until(&mut staged, due);
                }

                None => self.called.wait(&mut staged),
            }
        }
    }
}

pub fn blink(struck: Instant, now: Instant) -> (bool, Option<Instant>) {
    let since = now.saturating_duration_since(struck);

    if since >= BLINKS_FOR {
        return (true, None);
    }

    let phase = (since.as_millis() / BLINK.as_millis()) as u32;

    (phase.is_multiple_of(2), Some(struck + BLINK * (phase + 1)))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{BLINK, BLINKS_FOR, blink};

    #[test]
    fn a_cursor_blinks_after_a_key_and_rests_shown_after_a_while() {
        let struck = Instant::now();

        assert_eq!(blink(struck, struck), (true, Some(struck + BLINK)));
        assert_eq!(
            blink(struck, struck + BLINK + Duration::from_millis(1)),
            (false, Some(struck + 2 * BLINK))
        );
        assert_eq!(blink(struck, struck + BLINKS_FOR), (true, None));
    }
}
