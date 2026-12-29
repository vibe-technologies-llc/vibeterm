use std::time::{Duration, Instant};

use rustix::time::{ClockId, clock_gettime};
use vibeterm_core::{Key, KeyEvent, Modifiers};
use vibeterm_pty::Program;

use super::App;

const ROUNDS: usize = 200;
const WARMING: usize = 10;
const LEAST_PAUSE: Duration = Duration::from_millis(25);
const PAUSES: u32 = 17;
const LOST_AFTER: Duration = Duration::from_millis(500);

#[derive(Debug)]
pub(super) struct Measuring {
    typed_at: Option<Duration>,
    next_at: Instant,
    round: usize,
    taken: Vec<Duration>,
    lost: usize,
}

impl Measuring {
    pub fn new() -> Self {
        Self {
            typed_at: None,
            next_at: Instant::now() + LOST_AFTER,
            round: 0,
            taken: Vec::with_capacity(ROUNDS),
            lost: 0,
        }
    }

    pub fn what_echoes() -> Program {
        Program {
            args: vec!["-c".into(), "stty raw -echo; exec cat".into()],
            ..Program::shell("/bin/sh".into())
        }
    }

    pub fn next_at(&self) -> Instant {
        self.next_at
    }

    fn rest(&mut self) {
        self.round += 1;
        self.typed_at = None;
        self.next_at = Instant::now()
            + LEAST_PAUSE
            + Duration::from_millis((self.round as u32 * 7 % PAUSES).into());
    }

    fn told(&mut self) -> String {
        self.taken.sort_unstable();

        let at = |share: usize| {
            let place = (self.taken.len().saturating_sub(1)) * share / 100;

            self.taken
                .get(place)
                .copied()
                .unwrap_or_default()
                .as_secs_f64()
                * 1000.0
        };

        format!(
            "from a key to its presentation, over {} keys and {} lost\n  \
             least {:.2} ms, median {:.2} ms, 95th {:.2} ms, most {:.2} ms",
            self.taken.len(),
            self.lost,
            at(0),
            at(50),
            at(95),
            at(100),
        )
    }
}

impl App {
    pub(super) fn type_to_measure(&mut self, now: Instant) {
        let is_ready = self.is_focused && !self.open.is_empty();
        let Some(measuring) = &mut self.measuring else {
            return;
        };

        if !is_ready || measuring.next_at > now {
            if !is_ready {
                measuring.next_at = now + LEAST_PAUSE;
            }

            return;
        }

        if measuring.typed_at.is_some() {
            measuring.lost += 1;
            measuring.rest();
        }

        if measuring.round >= ROUNDS + WARMING {
            println!("{}", measuring.told());
            self.is_over = true;
            return;
        }

        measuring.typed_at = Some(monotonic());
        measuring.next_at = now + LOST_AFTER;
        self.take_key(&KeyEvent {
            text: "x".to_owned(),
            ..KeyEvent::pressed(Key::Letter('x'), Modifiers::NONE)
        });
    }

    pub(super) fn take_presented(&mut self, nanoseconds: u64) {
        let Some(measuring) = &mut self.measuring else {
            return;
        };
        let presented = Duration::from_nanos(nanoseconds);

        if let Some(typed) = measuring.typed_at
            && let Some(taken) = presented.checked_sub(typed)
        {
            if measuring.round >= WARMING {
                measuring.taken.push(taken);
            }

            measuring.rest();
            self.stage.answer_was_timed();
        }
    }
}

fn monotonic() -> Duration {
    let now = clock_gettime(ClockId::Monotonic);

    Duration::new(now.tv_sec.unsigned_abs(), now.tv_nsec as u32)
}
