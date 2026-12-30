use std::time::{Duration, Instant};

use vibeterm_config::{CursorMotion, CursorSpeed};
use vibeterm_render::CursorPath;

const LONGEST_STEP: f32 = 0.05;
const FIRST_STEP: f32 = 0.008;
const NEAR_ENOUGH: f32 = 0.5;
const A_SMALL_STEP: f32 = 2.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Motions {
    pub cursor: CursorMotion,
    pub speed: CursorSpeed,
    pub scrolls: bool,
    pub is_still: bool,
}

#[derive(Clone, Copy, Debug)]
struct Going {
    head: (f32, f32),
    tail: (f32, f32),
    to: (f32, f32),
    last: Option<Instant>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CursorGlide {
    going: Option<Going>,
    waits_since: Option<Instant>,
    away: Option<Away>,
}

#[derive(Clone, Copy, Debug)]
struct Away {
    since: Instant,
    column: f32,
    rests_since: Instant,
}

impl Going {
    const fn resting_at(to: (f32, f32)) -> Self {
        Self {
            head: to,
            tail: to,
            to,
            last: None,
        }
    }
}

impl CursorGlide {
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    pub fn wait_for_a_prompt(
        &mut self,
        longest: Option<Duration>,
        to: (f32, f32),
        now: Instant,
    ) -> Option<CursorPath> {
        let Some(longest) = longest else {
            self.waits_since = None;
            return None;
        };

        let since = *self.waits_since.get_or_insert(now);
        let going = self.going.as_mut()?;

        if going.to == to || now.saturating_duration_since(since) >= longest {
            return None;
        }

        going.head = going.to;
        going.tail = going.to;
        going.last = None;

        let from_there = (going.to.0 - to.0, going.to.1 - to.1);

        Some(CursorPath {
            head: from_there,
            tail: from_there,
        })
    }

    pub fn follow_what_is_written(
        &mut self,
        to: (f32, f32),
        a_cell: f32,
        now: Instant,
    ) -> Option<CursorPath> {
        const RESTS_AFTER: Duration = Duration::from_millis(40);
        const LONGEST_AWAY: Duration = Duration::from_millis(100);

        let shown = self.going.map_or(to, |going| going.to);

        let is_near = shown.1 == to.1 && (shown.0 - to.0).abs() <= A_SMALL_STEP * a_cell;
        let is_there = to.0 == 0.0 || to.0 == shown.0 || is_near;

        let away = self.away.get_or_insert(Away {
            since: now,
            column: to.0,
            rests_since: now,
        });

        if away.column != to.0 {
            away.column = to.0;
            away.rests_since = now;
        }

        let has_come_to_rest = now.saturating_duration_since(away.rests_since) >= RESTS_AFTER
            || now.saturating_duration_since(away.since) >= LONGEST_AWAY;

        if is_there || has_come_to_rest {
            self.away = None;
            self.going = Some(Going::resting_at(to));
            return None;
        }

        self.going = Some(Going::resting_at((shown.0, to.1)));

        let from_there = (shown.0 - to.0, 0.0);

        Some(CursorPath {
            head: from_there,
            tail: from_there,
        })
    }

    pub fn go_to(
        &mut self,
        to: (f32, f32),
        a_cell: f32,
        motion: CursorMotion,
        speed: CursorSpeed,
        now: Instant,
    ) -> Option<CursorPath> {
        let (head_in, tail_in) = match motion {
            CursorMotion::None => (0.0, 0.0),
            CursorMotion::Glide => (0.025, 0.025),
            CursorMotion::Trail => (0.0, 0.055),
        };

        self.away = None;

        let settled = Going::resting_at(to);
        let going = self.going.get_or_insert(settled);

        let is_resting = going.last.is_none();
        let is_a_small_step =
            going.to.1 == to.1 && (going.to.0 - to.0).abs() <= A_SMALL_STEP * a_cell;

        going.to = to;

        if going.head == to && going.tail == to
            || motion == CursorMotion::None
            || is_resting && is_a_small_step
        {
            *going = settled;
            return None;
        }

        let step = going.last.map_or(FIRST_STEP, |last| {
            now.saturating_duration_since(last)
                .as_secs_f32()
                .min(LONGEST_STEP)
        }) * speed.factor();

        going.head = nearer(going.head, to, step, head_in);
        going.tail = nearer(going.tail, to, step, tail_in);
        going.last = Some(now);

        if going.head == to && going.tail == to {
            *going = settled;
            return None;
        }

        let from_there = |at: (f32, f32)| (at.0 - to.0, at.1 - to.1);

        Some(CursorPath {
            head: from_there(going.head),
            tail: from_there(going.tail),
        })
    }
}

fn nearer(from: (f32, f32), to: (f32, f32), step: f32, settles_in: f32) -> (f32, f32) {
    if settles_in == 0.0 {
        return to;
    }

    let share = (-step / settles_in).exp();
    let away = ((from.0 - to.0) * share, (from.1 - to.1) * share);

    if away.0.hypot(away.1) < NEAR_ENOUGH {
        to
    } else {
        (to.0 + away.0, to.1 + away.1)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use vibeterm_config::{CursorMotion, CursorSpeed};

    use super::CursorGlide;

    const FRAME: Duration = Duration::from_millis(16);

    #[test]
    fn a_cursor_first_seen_is_where_it_is() {
        let mut glide = CursorGlide::default();

        assert_eq!(
            glide.go_to(
                (50.0, 20.0),
                10.0,
                CursorMotion::Glide,
                CursorSpeed::Normal,
                Instant::now()
            ),
            None
        );
    }

    #[test]
    fn a_cursor_glides_ever_nearer_and_rests_soon() {
        let mut glide = CursorGlide::default();
        let start = Instant::now();

        glide.go_to(
            (0.0, 0.0),
            10.0,
            CursorMotion::Glide,
            CursorSpeed::Normal,
            start,
        );

        let mut last = f32::MAX;
        let mut frames = 0;

        while let Some(path) = glide.go_to(
            (200.0, 0.0),
            10.0,
            CursorMotion::Glide,
            CursorSpeed::Normal,
            start + frames * FRAME,
        ) {
            let left = path.head.0.abs();

            assert!(left < last);

            last = left;
            frames += 1;
        }

        assert!(frames * FRAME < Duration::from_millis(250), "{frames}");
    }

    #[test]
    fn a_trail_follows_a_cursor_that_is_there_at_once() {
        let mut glide = CursorGlide::default();
        let start = Instant::now();

        glide.go_to(
            (0.0, 0.0),
            10.0,
            CursorMotion::Trail,
            CursorSpeed::Normal,
            start,
        );

        let path = glide
            .go_to(
                (200.0, 40.0),
                10.0,
                CursorMotion::Trail,
                CursorSpeed::Normal,
                start + FRAME,
            )
            .unwrap();

        assert_eq!(path.head, (0.0, 0.0));
        assert!(path.tail.0 < 0.0 && path.tail.1 < 0.0);
    }

    #[test]
    fn a_letter_typed_moves_it_at_once() {
        let mut glide = CursorGlide::default();
        let start = Instant::now();

        glide.go_to(
            (0.0, 0.0),
            10.0,
            CursorMotion::Glide,
            CursorSpeed::Normal,
            start,
        );

        for (frame, x) in [(1, 10.0), (2, 30.0), (3, 20.0)] {
            assert_eq!(
                glide.go_to(
                    (x, 0.0),
                    10.0,
                    CursorMotion::Glide,
                    CursorSpeed::Normal,
                    start + frame * FRAME
                ),
                None
            );
        }

        assert!(
            glide
                .go_to(
                    (0.0, 20.0),
                    10.0,
                    CursorMotion::Glide,
                    CursorSpeed::Normal,
                    start + 4 * FRAME
                )
                .is_some()
        );
    }

    #[test]
    fn a_cursor_waits_where_it_was_for_the_prompt_that_follows_a_clear() {
        const HOME: (f32, f32) = (0.0, 0.0);
        const PROMPT: (f32, f32) = (300.0, 0.0);
        const LONGEST: Option<Duration> = Some(Duration::from_millis(150));

        let start = Instant::now();
        let mut glide = CursorGlide::default();
        let go_to = |glide: &mut CursorGlide, to, frame| {
            glide.go_to(
                to,
                10.0,
                CursorMotion::Glide,
                CursorSpeed::Normal,
                start + frame * FRAME,
            )
        };

        go_to(&mut glide, PROMPT, 0);

        for frame in 1..5 {
            let waiting = glide.wait_for_a_prompt(LONGEST, HOME, start + frame * FRAME);

            assert_eq!(waiting.unwrap().head, PROMPT);
        }

        assert_eq!(
            glide.wait_for_a_prompt(None, PROMPT, start + 5 * FRAME),
            None
        );
        assert_eq!(go_to(&mut glide, PROMPT, 5), None);

        assert!(
            glide
                .wait_for_a_prompt(LONGEST, HOME, start + 6 * FRAME)
                .is_some()
        );
        assert_eq!(
            glide.wait_for_a_prompt(LONGEST, HOME, start + 30 * FRAME),
            None
        );
        assert!(go_to(&mut glide, HOME, 30).is_some());
    }

    #[test]
    fn a_line_written_over_and_over_never_takes_the_cursor_along() {
        let mut glide = CursorGlide::default();
        let start = Instant::now();

        let mut row = 0.0;

        for frame in 0..200 {
            let column = if frame % 3 == 0 {
                0.0
            } else {
                300.0 + frame as f32
            };
            let to = (column, row);

            let away = glide
                .follow_what_is_written(to, 10.0, start + frame * FRAME)
                .map_or(0.0, |path| {
                    assert_eq!(path.head, path.tail);
                    assert_eq!(path.head.1, 0.0);

                    path.head.0
                });

            assert_eq!(to.0 + away, 0.0, "{frame}");

            row += 20.0;
        }
    }

    #[test]
    fn what_is_written_takes_the_cursor_along_once_it_rests_or_goes_on() {
        let start = Instant::now();

        for grows_by in [0.0, 50.0] {
            let mut glide = CursorGlide::default();

            glide.follow_what_is_written((0.0, 0.0), 10.0, start);

            let frames = (1..60)
                .take_while(|frame| {
                    glide
                        .follow_what_is_written(
                            (300.0 + grows_by * *frame as f32, 0.0),
                            10.0,
                            start + *frame * FRAME,
                        )
                        .is_some()
                })
                .count();

            assert!((2..8).contains(&frames), "{frames}");
        }
    }

    #[test]
    fn without_motion_nothing_is_on_its_way() {
        let mut glide = CursorGlide::default();
        let now = Instant::now();

        glide.go_to(
            (0.0, 0.0),
            10.0,
            CursorMotion::None,
            CursorSpeed::Normal,
            now,
        );

        assert_eq!(
            glide.go_to(
                (90.0, 0.0),
                10.0,
                CursorMotion::None,
                CursorSpeed::Normal,
                now
            ),
            None
        );
    }

    #[test]
    fn a_faster_cursor_is_there_sooner() {
        let frames_at = |speed: CursorSpeed| {
            let mut glide = CursorGlide::default();
            let start = Instant::now();

            glide.go_to((0.0, 0.0), 10.0, CursorMotion::Trail, speed, start);

            (0..)
                .take_while(|frame| {
                    glide
                        .go_to(
                            (900.0, 0.0),
                            10.0,
                            CursorMotion::Trail,
                            speed,
                            start + *frame * FRAME,
                        )
                        .is_some()
                })
                .count()
        };

        let frames = [
            CursorSpeed::Slow,
            CursorSpeed::Normal,
            CursorSpeed::Fast,
            CursorSpeed::Fastest,
        ]
        .map(frames_at);

        assert!(
            frames.is_sorted_by(|slower, faster| slower > faster),
            "{frames:?}"
        );
    }
}
