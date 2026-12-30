use std::{
    hint, mem,
    sync::atomic::{AtomicBool, Ordering},
};

use parking_lot::{Condvar, Mutex};

const MOST_AHEAD: usize = 1 << 18;
const LEAST_OF_A_FLOOD: usize = 1 << 11;
const PIECES_OF_A_FLOOD: u32 = 8;
const LOOKS_BEFORE_SLEEP: u32 = 1 << 12;

#[derive(Default)]
struct Ahead {
    bytes: Vec<u8>,
    is_being_taken: bool,
    is_over: bool,
}

#[derive(Default)]
pub struct Flood {
    ahead: Mutex<Ahead>,
    has_more: AtomicBool,
    given: Condvar,
    taken: Condvar,
}

#[derive(Default)]
pub struct Rush {
    pieces: u32,
}

impl Rush {
    pub fn is_on_after(&mut self, length: usize) -> bool {
        self.pieces = if length >= LEAST_OF_A_FLOOD {
            (self.pieces + 1).min(PIECES_OF_A_FLOOD)
        } else {
            self.pieces.saturating_sub(1)
        };

        self.pieces == PIECES_OF_A_FLOOD
    }
}

impl Flood {
    pub fn has_run_dry(&self) -> bool {
        let ahead = self.ahead.lock();

        ahead.bytes.is_empty() && !ahead.is_being_taken
    }

    pub fn give(&self, bytes: &[u8]) {
        let mut ahead = self.ahead.lock();

        while ahead.bytes.len() >= MOST_AHEAD {
            self.taken.wait(&mut ahead);
        }

        ahead.bytes.extend_from_slice(bytes);
        self.has_more.store(true, Ordering::Release);
        drop(ahead);
        self.given.notify_one();
    }

    pub fn end(&self) {
        self.ahead.lock().is_over = true;
        self.has_more.store(true, Ordering::Release);
        self.given.notify_one();
    }

    pub fn cut_short(&self) {
        let mut ahead = self.ahead.lock();

        ahead.bytes.clear();
        ahead.is_over = true;
        self.has_more.store(true, Ordering::Release);
        drop(ahead);
        self.given.notify_one();
    }

    pub fn take_each(&self, mut take: impl FnMut(&[u8])) {
        let mut bytes = Vec::new();

        while self.take_into(&mut bytes) {
            take(&bytes);
        }
    }

    fn take_into(&self, bytes: &mut Vec<u8>) -> bool {
        bytes.clear();
        self.ahead.lock().is_being_taken = false;

        for _ in 0..LOOKS_BEFORE_SLEEP {
            if self.has_more.load(Ordering::Acquire) {
                break;
            }

            hint::spin_loop();
        }

        let mut ahead = self.ahead.lock();

        while ahead.bytes.is_empty() {
            if ahead.is_over {
                return false;
            }

            self.given.wait(&mut ahead);
        }

        mem::swap(&mut ahead.bytes, bytes);
        ahead.is_being_taken = true;
        self.has_more.store(false, Ordering::Release);
        drop(ahead);
        self.taken.notify_one();
        true
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::{Flood, LEAST_OF_A_FLOOD, MOST_AHEAD, PIECES_OF_A_FLOOD, Rush};

    #[test]
    fn everything_given_is_taken_in_order_and_then_it_ends() {
        let flood = Flood::default();
        let given: Vec<u8> = (0..4 * MOST_AHEAD).map(|place| place as u8).collect();
        let mut taken = Vec::new();

        thread::scope(|scope| {
            scope.spawn(|| {
                for piece in given.chunks(4_099) {
                    flood.give(piece);
                }

                flood.end();
            });

            flood.take_each(|bytes| taken.extend_from_slice(bytes));
        });

        assert!(taken == given);
        assert!(flood.has_run_dry());
    }

    #[test]
    fn what_a_key_brings_back_is_no_flood_and_a_file_is_one() {
        let mut rush = Rush::default();

        assert!((0..100).all(|_| !rush.is_on_after(80)));

        for _ in 1..PIECES_OF_A_FLOOD {
            assert!(!rush.is_on_after(LEAST_OF_A_FLOOD));
        }

        assert!(rush.is_on_after(LEAST_OF_A_FLOOD));
        assert!(!rush.is_on_after(80));
    }

    #[test]
    fn cutting_a_flood_short_drops_what_was_not_yet_taken() {
        let flood = Flood::default();
        let mut taken = Vec::new();

        flood.give(&[1; 1024]);
        flood.cut_short();
        flood.take_each(|bytes| taken.extend_from_slice(bytes));

        assert!(taken.is_empty());
        assert!(flood.has_run_dry());
    }
}
