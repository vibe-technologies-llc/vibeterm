use std::{fmt, sync::Arc};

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

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Size {
    Small,
    #[default]
    Plain,
    Large,
    Terminal,
    Code,
}

impl Size {
    pub const fn is_of_the_terminal(self) -> bool {
        matches!(self, Self::Terminal | Self::Code)
    }
}

pub trait Ruler: fmt::Debug + Send + Sync {
    fn width_of(&self, text: &str, size: Size, is_bold: bool) -> f32;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Letters {
    pub width: f32,
    pub height: f32,
    pub baseline: f32,
    pub capital: f32,
}

#[derive(Clone, Debug)]
pub struct Measure {
    pub scale: f32,
    pub small: Letters,
    pub plain: Letters,
    pub large: Letters,
    pub terminal: Letters,
    pub code: Letters,
    pub ruler: Option<Arc<dyn Ruler>>,
}

impl Letters {
    pub fn like(width: f32, height: f32) -> Self {
        Self {
            width,
            height,
            baseline: (height * 0.78).round(),
            capital: (height * 0.56).round(),
        }
    }

    pub fn top_within(&self, y: f32, height: f32) -> f32 {
        y.round() + ((height - self.capital) / 2.0).floor() - (self.baseline - self.capital)
    }
}

impl Measure {
    pub fn beside_the_letters(&self, within: Rect, side: f32) -> Rect {
        self.beside(self.plain.capital, within, side)
    }

    pub fn beside_the_name(&self, within: Rect, side: f32) -> Rect {
        const OF_A_CAPITAL: f32 = 0.75;

        self.beside((self.plain.capital * OF_A_CAPITAL).round(), within, side)
    }

    fn beside(&self, letters: f32, within: Rect, side: f32) -> Rect {
        let capital = self.plain.capital;
        let side = self.of(side);
        let side = side - (side - letters).rem_euclid(2.0);

        let baseline = within.y.round() + ((within.height - capital) / 2.0).floor() + capital;

        Rect::new(
            (within.x + (within.width - side) / 2.0).round(),
            baseline - (letters + side) / 2.0,
            side,
            side,
        )
    }

    pub fn like(scale: f32, width: f32, height: f32) -> Self {
        let letters = |share: f32| Letters::like((width * share).round(), (height * share).round());

        Self {
            scale,
            small: letters(0.9),
            plain: letters(1.0),
            large: letters(1.6),
            terminal: letters(1.2),
            code: letters(0.9),
            ruler: None,
        }
    }

    pub fn of(&self, length: f32) -> f32 {
        (length * self.scale).round()
    }

    pub fn letters(&self, size: Size) -> Letters {
        match size {
            Size::Small => self.small,
            Size::Plain => self.plain,
            Size::Large => self.large,
            Size::Terminal => self.terminal,
            Size::Code => self.code,
        }
    }

    pub fn width_of(&self, text: &str) -> f32 {
        self.width_in(Size::Plain, text)
    }

    pub fn width_in(&self, size: Size, text: &str) -> f32 {
        self.width_as(size, false, text)
    }

    pub fn width_as(&self, size: Size, is_bold: bool, text: &str) -> f32 {
        match &self.ruler {
            Some(ruler) if !size.is_of_the_terminal() => ruler.width_of(text, size, is_bold).ceil(),
            _ => text.chars().map(columns).sum::<usize>() as f32 * self.letters(size).width,
        }
    }

    pub fn fitted(&self, text: &str, width: f32) -> String {
        self.fitted_in(Size::Plain, text, width)
    }

    pub fn fitted_in(&self, size: Size, text: &str, width: f32) -> String {
        self.fitted_as(size, false, text, width)
    }

    pub fn fitted_as(&self, size: Size, is_bold: bool, text: &str, width: f32) -> String {
        const CUT: char = '…';

        if self.width_as(size, is_bold, text) <= width {
            return text.to_owned();
        }

        let cut_at = |end: usize| format!("{}{CUT}", &text[..end]);
        let end = longest(text, |end| {
            self.width_as(size, is_bold, &cut_at(end)) <= width
        });

        match end {
            Some(end) => cut_at(end),
            None => String::new(),
        }
    }

    pub fn start_that_fits<'a>(
        &self,
        size: Size,
        is_bold: bool,
        text: &'a str,
        width: f32,
    ) -> &'a str {
        let end = longest(text, |end| {
            self.width_as(size, is_bold, &text[..end]) <= width
        });

        &text[..end.unwrap_or(0)]
    }

    pub fn fitted_at_both_ends(&self, text: &str, width: f32, is_bold: bool) -> String {
        let width_of = |text: &str| self.width_as(Size::Plain, is_bold, text);

        if width_of(text) <= width {
            return text.to_owned();
        }

        let start = self.fitted_as(Size::Plain, is_bold, text, width * 0.4);

        if start.chars().count() < 2 {
            return self.fitted_as(Size::Plain, is_bold, text, width);
        }

        let mut places: Vec<usize> = text.char_indices().map(|(place, _)| place).collect();

        places.push(text.len());

        let first = places
            .partition_point(|place| width_of(&format!("{start}{}", &text[*place..])) > width);

        format!(
            "{start}{}",
            places.get(first).map_or("", |place| &text[*place..])
        )
    }
}

pub fn longest(text: &str, fits: impl Fn(usize) -> bool) -> Option<usize> {
    let mut places: Vec<usize> = text.char_indices().map(|(place, _)| place).collect();

    places.push(text.len());

    let count = places.partition_point(|place| fits(*place));

    count.checked_sub(1).map(|last| places[last])
}

pub fn columns(letter: char) -> usize {
    unicode_width::UnicodeWidthChar::width(letter).unwrap_or(0)
}

#[cfg(test)]
pub mod tests {
    use std::sync::Arc;

    use super::{Letters, Measure, Rect, Ruler, Size};

    #[derive(Debug)]
    struct Uneven;

    impl Ruler for Uneven {
        fn width_of(&self, text: &str, size: Size, is_bold: bool) -> f32 {
            let share = |letter: char| match letter {
                'i' | 'l' | 'j' | '.' | ' ' | '1' => 0.32,
                'm' | 'w' | '%' | '…' | '?' => 0.93,
                _ => 0.61,
            };
            let pixels = match size {
                Size::Small => 12.0,
                Size::Large => 20.0,
                _ => 13.0,
            };

            let weight = if is_bold { 1.08 } else { 1.0 };

            text.chars().map(share).sum::<f32>() * pixels * weight
        }
    }

    pub fn uneven() -> Measure {
        Measure {
            ruler: Some(Arc::new(Uneven)),
            ..Measure::like(1.0, 8.0, 16.0)
        }
    }

    fn measure() -> Measure {
        Measure::like(1.0, 10.0, 20.0)
    }

    #[test]
    fn a_sign_has_its_middle_where_the_capitals_beside_it_have_theirs() {
        for (scale, height) in [
            (1.0, 16.0),
            (1.0, 17.0),
            (1.25, 21.0),
            (1.5, 25.0),
            (2.0, 34.0),
        ] {
            let measure = Measure::like(scale, 8.0, height);
            let letters = &measure.plain;

            for within in [
                Rect::new(3.0, 6.0, 40.0, 32.0),
                Rect::new(3.0, 5.0, 41.0, 37.0),
            ] {
                let top = letters.top_within(within.y, within.height);
                let middle = top + letters.baseline - letters.capital / 2.0;

                for side in [5.0, 11.0, 14.0, 16.0, 18.0] {
                    let sign = measure.beside_the_letters(within, side);

                    assert_eq!(sign.y + sign.height / 2.0, middle, "{scale} {side}");
                    assert_eq!(sign.y.fract(), 0.0, "{scale} {side}");
                }
            }
        }
    }

    #[test]
    fn capitals_have_as_much_room_above_as_below_to_the_pixel() {
        for (height, capital) in [(26.0, 9.0), (28.0, 10.0), (57.0, 9.0), (18.0, 9.0)] {
            let letters = Letters {
                width: 8.0,
                height: 17.0,
                baseline: 13.0,
                capital,
            };

            let above = letters.top_within(0.0, height) + letters.baseline - letters.capital;
            let below = height - above - capital;

            assert!((0.0..=1.0).contains(&(below - above)), "{height} {capital}");
        }
    }

    #[test]
    fn text_too_wide_is_cut_with_a_mark_and_still_fits() {
        for (text, width, expected) in [
            ("short", 50.0, "short"),
            ("longer", 50.0, "long…"),
            ("漢字漢字", 50.0, "漢字…"),
            ("漢字漢字", 40.0, "漢…"),
            ("any", 5.0, ""),
        ] {
            let fitted = measure().fitted(text, width);

            assert_eq!(fitted, expected);
            assert!(measure().width_of(&fitted) <= width);
        }
    }

    #[test]
    fn a_title_too_wide_keeps_its_start_and_more_of_its_end() {
        let fitted = measure().fitted_at_both_ends("me@here:/a/long/way/down", 100.0, false);

        assert_eq!(fitted, "me@…y/down");
        assert_eq!(measure().fitted_at_both_ends("short", 50.0, false), "short");
        assert_eq!(measure().fitted_at_both_ends("fish", 31.0, false), "fi…");
        assert!(
            measure().width_of(&measure().fitted_at_both_ends("漢字漢字漢字", 70.0, false)) <= 70.0
        );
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
