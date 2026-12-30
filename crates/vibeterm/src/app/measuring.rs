use std::time::{Duration, Instant};

use rustix::time::{ClockId, clock_gettime};
use vibeterm_core::{Key, KeyEvent, Modifiers};
use vibeterm_pty::Program;

use super::App;

const ROUNDS: usize = 200;
const ROUNDS_AFTER_A_REST: usize = 20;
const WARMING: usize = 10;
const LEAST_PAUSE: Duration = Duration::from_millis(25);
const PAUSES: u32 = 17;
const A_REST: Duration = Duration::from_millis(600);
const LOST_AFTER: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug)]
struct Typed {
    at: Instant,
    on_the_clock: Duration,
    is_handed_over: bool,
}

#[derive(Debug, Default)]
struct Taken {
    handed_over: Vec<Duration>,
    presented: Vec<Duration>,
}

#[derive(Debug)]
pub(super) struct Measuring {
    typed: Option<Typed>,
    next_at: Instant,
    round: usize,
    in_a_row: Taken,
    after_a_rest: Taken,
    lost: usize,
}

impl Taken {
    fn told(&mut self, after: &str) -> String {
        format!(
            "{after}, over {} keys\n  to the frame handed over: {}\n  to its presentation: {}",
            self.presented.len(),
            spread_of(&mut self.handed_over),
            spread_of(&mut self.presented),
        )
    }
}

impl Measuring {
    pub fn new() -> Self {
        Self {
            typed: None,
            next_at: Instant::now() + LOST_AFTER,
            round: 0,
            in_a_row: Taken::default(),
            after_a_rest: Taken::default(),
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

    fn is_after_a_rest(&self) -> bool {
        self.round >= WARMING + ROUNDS
    }

    fn is_over(&self) -> bool {
        self.round >= WARMING + ROUNDS + ROUNDS_AFTER_A_REST
    }

    fn taken(&mut self) -> Option<&mut Taken> {
        if self.round < WARMING {
            None
        } else if self.is_after_a_rest() {
            Some(&mut self.after_a_rest)
        } else {
            Some(&mut self.in_a_row)
        }
    }

    fn rest(&mut self) {
        self.round += 1;
        self.typed = None;

        let pause = if self.is_after_a_rest() {
            A_REST
        } else {
            LEAST_PAUSE
        };

        self.next_at =
            Instant::now() + pause + Duration::from_millis((self.round as u32 * 7 % PAUSES).into());
    }

    fn told(&mut self) -> String {
        format!(
            "{}\n{}\n{} keys lost",
            self.in_a_row.told("From a key"),
            self.after_a_rest.told("From a key after a rest"),
            self.lost,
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

        if measuring.typed.is_some() {
            measuring.lost += 1;
            measuring.rest();
        }

        if measuring.is_over() {
            println!("{}", measuring.told());
            self.is_over = true;
            return;
        }

        measuring.typed = Some(Typed {
            at: Instant::now(),
            on_the_clock: monotonic(),
            is_handed_over: false,
        });
        measuring.next_at = now + LOST_AFTER;
        self.take_key(&KeyEvent {
            text: "x".to_owned(),
            ..KeyEvent::pressed(Key::Letter('x'), Modifiers::NONE)
        });
    }

    pub(super) fn take_handed_over(&mut self, at: Instant) {
        let Some(measuring) = &mut self.measuring else {
            return;
        };
        let Some(typed) = measuring
            .typed
            .as_mut()
            .filter(|typed| !typed.is_handed_over)
        else {
            return;
        };

        let Some(took) = at.checked_duration_since(typed.at) else {
            return;
        };

        typed.is_handed_over = true;

        if let Some(taken) = measuring.taken() {
            taken.handed_over.push(took);
        }
    }

    pub(super) fn take_presented(&mut self, nanoseconds: u64) {
        let Some(measuring) = &mut self.measuring else {
            return;
        };
        let presented = Duration::from_nanos(nanoseconds);

        if let Some(typed) = measuring.typed
            && let Some(took) = presented.checked_sub(typed.on_the_clock)
        {
            if let Some(taken) = measuring.taken() {
                taken.presented.push(took);
            }

            measuring.rest();
            self.stage.answer_was_timed();
        }
    }
}

fn spread_of(taken: &mut [Duration]) -> String {
    taken.sort_unstable();

    let at = |share: usize| {
        let place = taken.len().saturating_sub(1) * share / 100;

        taken.get(place).copied().unwrap_or_default().as_secs_f64() * 1000.0
    };

    format!(
        "least {:.2} ms, median {:.2} ms, 95th {:.2} ms, most {:.2} ms",
        at(0),
        at(50),
        at(95),
        at(100),
    )
}

fn monotonic() -> Duration {
    let now = clock_gettime(ClockId::Monotonic);

    Duration::new(now.tv_sec.unsigned_abs(), now.tv_nsec as u32)
}
