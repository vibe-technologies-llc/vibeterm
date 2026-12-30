use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};
use vibeterm_core::Rgb;
use vibeterm_render::{Hand, Marks};
use vibeterm_ui::{
    Label, Measure, PaneId, Reading, Rect, Scrollbar, Secret, Shape, Tiles, Track, Wear, Working,
};
use vibeterm_vt::{Colours, LinkSeen};
use vibeterm_wayland::Shown;

use crate::{
    motion::Motions,
    news::{Herald, News},
    shell::Shell,
};

const BLINK: Duration = Duration::from_millis(530);
const BLINKS_FOR: Duration = Duration::from_secs(10);

#[derive(Clone, Debug)]
pub struct Writing {
    pub serial: u64,
    pub hand: Hand,
}

#[derive(Clone)]
pub struct OnScreen {
    pub shell: Arc<Shell>,
    pub on: Rect,
    pub within: Rect,
    pub has_the_keys: bool,
    pub working: Working,
    pub track: Track,
    pub scrollbar: Scrollbar,
    pub reading: Reading,
    pub is_production: bool,
    pub marks: Option<Marks>,
    pub composing: String,
    pub pointed: Option<LinkSeen>,
    pub cells: Rect,
    pub labels: Vec<Label>,
    pub secret: Option<Secret>,
}

#[derive(Clone, Debug)]
pub struct Fade {
    pub from: Arc<Colours>,
    pub share: f32,
}

#[derive(Clone)]
pub struct Frame {
    pub size: (u32, u32),
    pub shown: Shown,
    pub window: Rect,
    pub is_hidden: bool,
    pub radius: f32,
    pub shadow: f32,
    pub opacity: f32,
    pub wear: Wear,
    pub measure: Measure,
    pub selection: Rgb,
    pub writing: Writing,
    pub screens: Vec<OnScreen>,
    pub tiles: Tiles,
    pub fade: Option<Fade>,
    pub is_focused: bool,
    pub motions: Motions,
    pub shapes: Vec<Shape>,
}

#[derive(Clone, Copy, Debug)]
pub enum Wake {
    WhenReady(Option<Instant>),
    RetryAt(Instant),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ready {
    Now,
    At(Instant),
    WhenTold,
}

#[derive(Clone)]
pub struct Turn {
    pub frame: Arc<Frame>,
    pub struck: Instant,
    pub is_an_answer: bool,
}

struct Staged {
    frame: Option<Arc<Frame>>,
    has_changed: bool,
    has_changed_beside: bool,
    is_owed: bool,
    is_answered: bool,
    is_seen: bool,
    is_over: bool,
    struck: Instant,
    listener: Option<Herald>,
}

pub struct Stage {
    staged: Mutex<Staged>,
    called: Condvar,
}

impl Staged {
    fn new() -> Self {
        Self {
            frame: None,
            has_changed: false,
            has_changed_beside: false,
            is_owed: false,
            is_answered: false,
            is_seen: true,
            is_over: false,
            struck: Instant::now(),
            listener: None,
        }
    }

    fn tell_the_listener(&mut self) {
        if let Some(listener) = self.listener.take() {
            listener.tell(News::HasChanged);
        }
    }

    fn takes_its_turn(&mut self, is_due: bool) -> bool {
        let has_changed = self.has_changed;
        let may_change = has_changed && (self.is_seen || self.is_owed)
            || self.has_changed_beside && self.is_seen;

        if !may_change && !(is_due && self.is_seen) {
            return false;
        }

        self.has_changed = false;
        self.has_changed_beside = false;
        self.is_owed &= !has_changed;
        self.is_seen = false;
        true
    }

    fn take_retry(&mut self) {
        self.has_changed = false;
        self.has_changed_beside = false;
        self.is_owed = false;
        self.is_seen = false;
    }

    fn ready_for(&mut self, wake: Wake, now: Instant, has_frame: bool) -> Ready {
        match wake {
            Wake::WhenReady(wakes_at) => {
                let is_due = wakes_at.is_some_and(|due| due <= now);

                if has_frame && self.takes_its_turn(is_due) {
                    return Ready::Now;
                }

                match wakes_at.filter(|_| self.is_seen) {
                    Some(due) => Ready::At(due),
                    None => Ready::WhenTold,
                }
            }

            Wake::RetryAt(at) => {
                if now < at {
                    return Ready::At(at);
                }

                if has_frame {
                    self.take_retry();
                    Ready::Now
                } else {
                    Ready::WhenTold
                }
            }
        }
    }
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            staged: Mutex::new(Staged::new()),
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
        staged.tell_the_listener();
        self.called.notify_one();
    }

    pub fn touched(&self, pane: PaneId) {
        let mut staged = self.staged.lock();

        let has_the_keys = staged
            .frame
            .iter()
            .flat_map(|frame| &frame.screens)
            .find(|screen| screen.shell.pane == pane)
            .map(|screen| screen.has_the_keys);

        match has_the_keys {
            Some(true) => {
                staged.has_changed = true;
                staged.is_answered = true;
            }

            Some(false) => staged.has_changed_beside = true,
            None => return,
        }

        staged.tell_the_listener();

        self.called.notify_one();
    }

    pub fn tell_of_a_change(&self, listener: Option<Herald>) {
        self.staged.lock().listener = listener;
    }

    pub fn struck(&self) {
        let mut staged = self.staged.lock();

        let was_still = staged.struck.elapsed() > BLINK;

        staged.struck = Instant::now();
        staged.is_owed = true;
        staged.is_answered = false;

        if was_still {
            staged.has_changed_beside = true;
            self.called.notify_one();
        }
    }

    pub fn answer_was_timed(&self) {
        self.staged.lock().is_answered = false;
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

    pub fn next(&self, wake: Wake) -> Option<Turn> {
        let mut staged = self.staged.lock();

        loop {
            if staged.is_over {
                return None;
            }

            let has_frame = staged.frame.is_some();

            match staged.ready_for(wake, Instant::now(), has_frame) {
                Ready::Now => {
                    if let Some(frame) = staged.frame.clone() {
                        return Some(Turn {
                            frame,
                            struck: staged.struck,
                            is_an_answer: staged.is_answered,
                        });
                    }
                }

                Ready::At(due) => {
                    self.called.wait_until(&mut staged, due);
                }

                Ready::WhenTold => self.called.wait(&mut staged),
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
    use std::{
        sync::Arc,
        thread,
        time::{Duration, Instant},
    };

    use super::{BLINK, BLINKS_FOR, Ready, Stage, Staged, Wake, blink};

    #[test]
    fn a_frame_of_a_motion_never_takes_the_one_a_key_is_owed() {
        let mut staged = Staged::new();

        staged.is_owed = true;

        assert!(staged.takes_its_turn(true));
        assert!(!staged.takes_its_turn(true));

        staged.has_changed = true;

        assert!(staged.takes_its_turn(false));

        staged.has_changed = true;

        assert!(!staged.takes_its_turn(true));
    }

    #[test]
    fn what_a_pane_beside_says_never_takes_the_frame_a_key_is_owed() {
        let mut staged = Staged::new();

        staged.is_owed = true;
        staged.has_changed_beside = true;

        assert!(staged.takes_its_turn(false));

        staged.has_changed_beside = true;

        assert!(!staged.takes_its_turn(false));

        staged.has_changed = true;

        assert!(staged.takes_its_turn(false));
        assert!(!staged.is_owed);
    }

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

    #[test]
    fn a_retry_waits_for_its_time_even_when_changes_arrive_and_takes_its_turn_unseen() {
        let now = Instant::now();
        let due = now + Duration::from_millis(50);

        let mut staged = Staged::new();

        staged.is_seen = false;
        staged.has_changed = true;
        staged.is_owed = true;

        assert_eq!(
            staged.ready_for(Wake::RetryAt(due), now, true),
            Ready::At(due)
        );
        assert_eq!(staged.ready_for(Wake::RetryAt(due), due, true), Ready::Now);
        assert!(!staged.has_changed);
        assert!(!staged.is_owed);
        assert!(!staged.is_seen);
    }

    #[test]
    fn a_waiting_retry_ends_at_once_when_the_stage_ends() {
        let stage = Arc::new(Stage::default());
        let ended = Arc::clone(&stage);
        let started = Instant::now();

        let waiter =
            thread::spawn(move || ended.next(Wake::RetryAt(started + Duration::from_secs(10))));

        thread::sleep(Duration::from_millis(10));
        stage.end();

        assert!(waiter.join().unwrap().is_none());
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
