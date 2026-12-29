use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const REMEMBERED: Duration = Duration::from_millis(90);
const RESTED_AFTER: Duration = Duration::from_millis(45);
const LEAST_MOVES: usize = 3;
const SLOWEST: f32 = 9.0;
const FASTEST: f32 = 600.0;

#[derive(Debug, Default)]
pub(super) struct Flick {
    moves: VecDeque<(Instant, f32)>,
}

impl Flick {
    pub fn moved(&mut self, lines: f32, now: Instant) {
        self.moves
            .retain(|(at, _)| now.saturating_duration_since(*at) <= REMEMBERED);
        self.moves.push_back((now, lines));
    }

    pub fn let_go(&mut self, now: Instant) -> Option<f32> {
        let moves = std::mem::take(&mut self.moves);
        let (first, _) = *moves.front()?;
        let (last, _) = *moves.back()?;

        let has_rested = now.saturating_duration_since(last) > RESTED_AFTER;
        let took = last.saturating_duration_since(first).as_secs_f32();

        if has_rested || moves.len() < LEAST_MOVES || took <= 0.0 {
            return None;
        }

        let went: f32 = moves.iter().skip(1).map(|(_, lines)| lines).sum();
        let speed = went / took;

        (speed.abs() >= SLOWEST).then(|| speed.clamp(-FASTEST, FASTEST))
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{FASTEST, Flick};

    const BETWEEN: Duration = Duration::from_millis(8);

    fn flicked(lines: f32, moves: u32) -> (Flick, Instant) {
        let began = Instant::now();
        let mut flick = Flick::default();

        for step in 0..moves {
            flick.moved(lines, began + step * BETWEEN);
        }

        (flick, began + moves * BETWEEN)
    }

    #[test]
    fn fingers_lifted_on_the_move_leave_the_speed_they_had() {
        let (mut flick, lifted) = flicked(0.4, 30);

        let speed = flick.let_go(lifted).unwrap();

        assert!((speed - 50.0).abs() < 1.0, "{speed}");
        assert_eq!(flick.let_go(lifted), None);

        let (mut flick, lifted) = flicked(-900.0, 30);

        assert_eq!(flick.let_go(lifted), Some(-FASTEST));
    }

    #[test]
    fn fingers_that_rested_or_barely_moved_leave_none() {
        let (mut rested, lifted) = flicked(0.4, 30);
        let (mut slow, slowly) = flicked(0.02, 30);
        let (mut short, shortly) = flicked(2.0, 2);

        assert_eq!(rested.let_go(lifted + Duration::from_millis(80)), None);
        assert_eq!(slow.let_go(slowly), None);
        assert_eq!(short.let_go(shortly), None);
    }
}
