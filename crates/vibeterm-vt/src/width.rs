use std::sync::LazyLock;

use unicode_width::UnicodeWidthChar;

const COMMON: usize = 1 << 16;
const WIDTH: u8 = 0b111;
const NO_WIDTH: u8 = WIDTH;
const APART: u8 = 0b1000;

static KINDS: LazyLock<Box<[u8]>> = LazyLock::new(|| {
    (0..COMMON as u32)
        .map(|code| char::from_u32(code).map_or(NO_WIDTH, kind_of))
        .collect()
});

#[derive(Clone, Copy)]
pub struct Widths(&'static [u8]);

impl Widths {
    pub fn known() -> Self {
        Self(&KINDS)
    }

    pub fn of(self, letter: char) -> Option<usize> {
        match self.0.get(letter as usize) {
            Some(kind) => Some(kind & WIDTH)
                .filter(|width| *width != NO_WIDTH)
                .map(usize::from),
            None => letter.width(),
        }
    }
}

pub fn width_of(letter: char) -> Option<usize> {
    match letter {
        ' '..='~' => Some(1),
        _ => Widths::known().of(letter),
    }
}

pub fn is_apart(letter: char) -> bool {
    KINDS
        .get(letter as usize)
        .is_some_and(|kind| kind & APART != 0)
}

fn kind_of(letter: char) -> u8 {
    let width = letter.width().map_or(NO_WIDTH, |width| width as u8);

    let is_apart = matches!(
        letter,
        ' '..='~'
            | '\u{c0}'..='\u{2ff}'
            | '\u{391}'..='\u{3a1}'
            | '\u{3a3}'..='\u{482}'
            | '\u{2190}'..='\u{2193}'
            | '\u{2500}'..='\u{259f}'
            | '\u{3041}'..='\u{3096}'
            | '\u{30a1}'..='\u{30fa}'
            | '\u{4e00}'..='\u{9fff}'
    );

    width | if is_apart { APART } else { 0 }
}

pub fn is_half_a_flag(letter: char) -> bool {
    ('\u{1f1e6}'..='\u{1f1ff}').contains(&letter)
}

#[cfg(test)]
mod tests {
    use unicode_segmentation::UnicodeSegmentation;
    use unicode_width::UnicodeWidthChar;

    use super::{is_apart, width_of};

    #[test]
    fn a_width_told_at_once_is_the_one_of_the_tables() {
        for letter in '\0'..=char::MAX {
            assert_eq!(width_of(letter), letter.width(), "{letter:?}");
        }
    }

    #[test]
    fn letters_that_stand_apart_join_none_of_their_kind() {
        let apart: Vec<char> = ('\0'..=char::MAX)
            .filter(|letter| is_apart(*letter))
            .collect();
        let text: String = apart.iter().collect();
        let twice: String = apart.iter().flat_map(|letter| [*letter; 2]).collect();

        assert_eq!(text.graphemes(true).count(), apart.len());
        assert_eq!(twice.graphemes(true).count(), 2 * apart.len());
    }
}
