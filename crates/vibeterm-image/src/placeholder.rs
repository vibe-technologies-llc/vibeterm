use vibeterm_core::Rgb;

pub const PLACEHOLDER: char = '\u{10eeee}';

const NUMBERS: [(u32, u32); 86] = [
    (0x0305, 0x0305),
    (0x030d, 0x030e),
    (0x0310, 0x0310),
    (0x0312, 0x0312),
    (0x033d, 0x033f),
    (0x0346, 0x0346),
    (0x034a, 0x034c),
    (0x0350, 0x0352),
    (0x0357, 0x0357),
    (0x035b, 0x035b),
    (0x0363, 0x036f),
    (0x0483, 0x0487),
    (0x0592, 0x0595),
    (0x0597, 0x0599),
    (0x059c, 0x05a1),
    (0x05a8, 0x05a9),
    (0x05ab, 0x05ac),
    (0x05af, 0x05af),
    (0x05c4, 0x05c4),
    (0x0610, 0x0617),
    (0x0657, 0x065b),
    (0x065d, 0x065e),
    (0x06d6, 0x06dc),
    (0x06df, 0x06e2),
    (0x06e4, 0x06e4),
    (0x06e7, 0x06e8),
    (0x06eb, 0x06ec),
    (0x0730, 0x0730),
    (0x0732, 0x0733),
    (0x0735, 0x0736),
    (0x073a, 0x073a),
    (0x073d, 0x073d),
    (0x073f, 0x0741),
    (0x0743, 0x0743),
    (0x0745, 0x0745),
    (0x0747, 0x0747),
    (0x0749, 0x074a),
    (0x07eb, 0x07f1),
    (0x07f3, 0x07f3),
    (0x0816, 0x0819),
    (0x081b, 0x0823),
    (0x0825, 0x0827),
    (0x0829, 0x082d),
    (0x0951, 0x0951),
    (0x0953, 0x0954),
    (0x0f82, 0x0f83),
    (0x0f86, 0x0f87),
    (0x135d, 0x135f),
    (0x17dd, 0x17dd),
    (0x193a, 0x193a),
    (0x1a17, 0x1a17),
    (0x1a75, 0x1a7c),
    (0x1b6b, 0x1b6b),
    (0x1b6d, 0x1b73),
    (0x1cd0, 0x1cd2),
    (0x1cda, 0x1cdb),
    (0x1ce0, 0x1ce0),
    (0x1dc0, 0x1dc1),
    (0x1dc3, 0x1dc9),
    (0x1dcb, 0x1dcc),
    (0x1dd1, 0x1de6),
    (0x1dfe, 0x1dfe),
    (0x20d0, 0x20d1),
    (0x20d4, 0x20d7),
    (0x20db, 0x20dc),
    (0x20e1, 0x20e1),
    (0x20e7, 0x20e7),
    (0x20e9, 0x20e9),
    (0x20f0, 0x20f0),
    (0x2cef, 0x2cf1),
    (0x2de0, 0x2dff),
    (0xa66f, 0xa66f),
    (0xa67c, 0xa67d),
    (0xa6f0, 0xa6f1),
    (0xa8e0, 0xa8f1),
    (0xaab0, 0xaab0),
    (0xaab2, 0xaab3),
    (0xaab7, 0xaab8),
    (0xaabe, 0xaabf),
    (0xaac1, 0xaac1),
    (0xfe20, 0xfe26),
    (0x10a0f, 0x10a0f),
    (0x10a38, 0x10a38),
    (0x1d185, 0x1d189),
    (0x1d1aa, 0x1d1ad),
    (0x1d242, 0x1d244),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub picture: u32,
    pub placement: u32,
    pub row: u32,
    pub column: u32,
}

impl Place {
    pub fn named_by(picture: u32, placement: u32, marks: &str, before: Option<Self>) -> Self {
        let mut numbers = marks.chars().map_while(number_of);

        let row = numbers.next();
        let column = numbers.next();
        let highest = numbers.next();

        let low = picture & 0x00ff_ffff;
        let follows = before.filter(|before| {
            before.picture & 0x00ff_ffff == low
                && before.placement == placement
                && row.is_none_or(|row| row == before.row)
                && column.is_none_or(|column| column == before.column + 1)
                && highest.is_none_or(|highest| highest == before.picture >> 24)
        });

        match follows {
            Some(before) => Self {
                column: before.column + 1,
                ..before
            },

            None => Self {
                picture: low | highest.unwrap_or(0) << 24,
                placement,
                row: row.unwrap_or(0),
                column: column.unwrap_or(0),
            },
        }
    }
}

pub fn id_in(colour: Rgb) -> u32 {
    u32::from_be_bytes([0, colour.red, colour.green, colour.blue])
}

fn number_of(mark: char) -> Option<u32> {
    let mark = u32::from(mark);
    let mut before = 0;

    for (first, last) in NUMBERS {
        if (first..=last).contains(&mark) {
            return Some(before + mark - first);
        }

        before += last - first + 1;
    }

    None
}

#[cfg(test)]
mod tests {
    use super::{Place, number_of};

    #[test]
    fn a_mark_is_the_number_kitty_gives_it() {
        assert_eq!(number_of('\u{305}'), Some(0));
        assert_eq!(number_of('\u{30d}'), Some(1));
        assert_eq!(number_of('\u{30e}'), Some(2));
        assert_eq!(number_of('\u{1d244}'), Some(296));
        assert_eq!(number_of('\u{301}'), None);
    }

    #[test]
    fn a_cell_that_leaves_marks_out_goes_on_from_the_one_before() {
        let first = Place::named_by(42, 0, "\u{30d}\u{305}\u{30e}", None);

        assert_eq!(
            first,
            Place {
                picture: 42 | 2 << 24,
                placement: 0,
                row: 1,
                column: 0
            }
        );

        let second = Place::named_by(42, 0, "", Some(first));
        let third = Place::named_by(42, 0, "\u{30d}", Some(second));

        assert_eq!((second.row, second.column), (1, 1));
        assert_eq!((third.column, third.picture), (2, first.picture));

        let elsewhere = Place::named_by(42, 0, "\u{305}\u{305}", Some(third));

        assert_eq!((elsewhere.row, elsewhere.column), (0, 0));
        assert_eq!(elsewhere.picture, 42);
    }
}
