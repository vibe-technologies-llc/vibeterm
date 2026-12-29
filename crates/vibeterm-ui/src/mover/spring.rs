pub const COMES: f32 = 21.0;
pub const GOES: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pub at: f32,
    speed: f32,
}

impl Spring {
    pub const fn resting(at: f32) -> Self {
        Self { at, speed: 0.0 }
    }

    pub fn go(&mut self, to: f32, step: f32, quickness: f32, near: f32) -> bool {
        const SLOW: f32 = 20.0;

        let away = self.at - to;
        let pushed = self.speed + quickness * away;
        let kept = (-quickness * step).exp();

        self.at = to + (away + pushed * step) * kept;
        self.speed = (self.speed - quickness * pushed * step) * kept;

        let rests = (self.at - to).abs() < near && self.speed.abs() < SLOW * near;

        if rests {
            *self = Self::resting(to);
        }

        !rests
    }

    pub fn is_no_farther_than(&mut self, reach: f32, to: f32) {
        self.at = self.at.clamp(to - reach, to + reach);
    }
}

#[cfg(test)]
mod tests {
    use super::{COMES, Spring};

    const NEAR: f32 = 0.25;

    fn after(steps: usize, step: f32) -> f32 {
        let mut spring = Spring::resting(0.0);

        for _ in 0..steps {
            spring.go(100.0, step, COMES, NEAR);
        }

        spring.at
    }

    #[test]
    fn a_spring_arrives_soon_and_never_goes_past() {
        let mut spring = Spring::resting(0.0);
        let mut frames = 0;
        let mut last = 0.0;

        while spring.go(300.0, 1.0 / 60.0, COMES, NEAR) {
            assert!(spring.at > last && spring.at < 300.0);

            last = spring.at;
            frames += 1;
        }

        assert_eq!(spring.at, 300.0);
        assert!((16..34).contains(&frames), "{frames}");
    }

    #[test]
    fn a_spring_is_as_far_after_a_time_however_often_it_is_drawn() {
        let slow = after(6, 1.0 / 60.0);
        let quick = after(24, 1.0 / 240.0);

        assert!((slow - quick).abs() < 0.01, "{slow} {quick}");
    }

    #[test]
    fn a_spring_turned_round_keeps_its_speed() {
        let mut spring = Spring::resting(0.0);

        for _ in 0..3 {
            spring.go(100.0, 0.016, COMES, NEAR);
        }

        let turned_at = spring.at;

        spring.go(0.0, 0.002, COMES, NEAR);

        assert!(spring.at > turned_at);
    }
}
