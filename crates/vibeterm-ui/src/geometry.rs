#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn holds(&self, x: f32, y: f32) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn inset(&self, by: f32) -> Self {
        Self {
            x: self.x + by,
            y: self.y + by,
            width: (self.width - 2.0 * by).max(0.0),
            height: (self.height - 2.0 * by).max(0.0),
        }
    }

    pub fn moved(&self, x: f32, y: f32) -> Self {
        Self {
            x: self.x + x,
            y: self.y + y,
            ..*self
        }
    }

    pub fn centered(&self, width: f32, height: f32) -> Self {
        Self {
            x: (self.x + (self.width - width) / 2.0).round(),
            y: (self.y + (self.height - height) / 2.0).round(),
            width,
            height,
        }
    }

    pub fn shared_with(&self, other: &Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);

        Self {
            x,
            y,
            width: (self.right().min(other.right()) - x).max(0.0),
            height: (self.bottom().min(other.bottom()) - y).max(0.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measure {
    pub scale: f32,
    pub letter_width: f32,
    pub letter_height: f32,
}

impl Measure {
    pub fn of(&self, length: f32) -> f32 {
        (length * self.scale).round()
    }

    pub fn width_of(&self, text: &str) -> f32 {
        text.chars().map(columns).sum::<usize>() as f32 * self.letter_width
    }

    pub fn fitted(&self, text: &str, width: f32) -> String {
        const CUT: char = '…';

        if self.width_of(text) <= width {
            return text.to_owned();
        }

        let mut room = (width / self.letter_width) as usize;
        let mut fitted = String::new();

        if room == 0 {
            return fitted;
        }

        room -= 1;

        for letter in text.chars() {
            let taken = columns(letter);

            if taken > room {
                break;
            }

            room -= taken;
            fitted.push(letter);
        }

        fitted.push(CUT);
        fitted
    }

    pub fn fitted_at_both_ends(&self, text: &str, width: f32) -> String {
        if self.width_of(text) <= width {
            return text.to_owned();
        }

        let start = self.fitted(text, width * 0.4);
        let left = width - self.width_of(&start);
        let mut room = (left / self.letter_width) as usize;
        let end: Vec<char> = text
            .chars()
            .rev()
            .take_while(|letter| {
                let taken = columns(*letter);
                let fits = taken <= room;

                room = room.saturating_sub(taken);
                fits
            })
            .collect();

        start.chars().chain(end.into_iter().rev()).collect()
    }
}

pub fn columns(letter: char) -> usize {
    unicode_width::UnicodeWidthChar::width(letter).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{Measure, Rect};

    const MEASURE: Measure = Measure {
        scale: 1.0,
        letter_width: 10.0,
        letter_height: 20.0,
    };

    #[test]
    fn text_too_wide_is_cut_with_a_mark_and_still_fits() {
        for (text, width, expected) in [
            ("short", 50.0, "short"),
            ("longer", 50.0, "long…"),
            ("漢字漢字", 50.0, "漢字…"),
            ("漢字漢字", 40.0, "漢…"),
            ("any", 5.0, ""),
        ] {
            let fitted = MEASURE.fitted(text, width);

            assert_eq!(fitted, expected);
            assert!(MEASURE.width_of(&fitted) <= width);
        }
    }

    #[test]
    fn a_title_too_wide_keeps_its_start_and_more_of_its_end() {
        let fitted = MEASURE.fitted_at_both_ends("me@here:/a/long/way/down", 100.0);

        assert_eq!(fitted, "me@…y/down");
        assert_eq!(MEASURE.fitted_at_both_ends("short", 50.0), "short");
        assert!(MEASURE.width_of(&MEASURE.fitted_at_both_ends("漢字漢字漢字", 70.0)) <= 70.0);
    }

    #[test]
    fn a_rectangle_holds_its_first_corner_and_not_its_last() {
        let rect = Rect::new(10.0, 10.0, 5.0, 5.0);

        assert!(rect.holds(10.0, 10.0));
        assert!(!rect.holds(15.0, 15.0));
        assert_eq!(
            rect.shared_with(&Rect::new(12.0, 0.0, 10.0, 12.0)),
            Rect::new(12.0, 10.0, 3.0, 2.0)
        );
        assert_eq!(
            rect.shared_with(&Rect::new(90.0, 90.0, 1.0, 1.0)).width,
            0.0
        );
    }
}
