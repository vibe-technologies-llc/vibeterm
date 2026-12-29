#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Charset {
    #[default]
    Ascii,
    British,
    LineDrawing,
}

impl Charset {
    pub const fn designated_by(last: u8) -> Self {
        match last {
            b'0' | b'2' => Self::LineDrawing,
            b'A' => Self::British,
            _ => Self::Ascii,
        }
    }

    pub const fn drawn(self, letter: char) -> char {
        match self {
            Self::Ascii => letter,

            Self::British => match letter {
                '#' => '£',
                letter => letter,
            },

            Self::LineDrawing => match letter {
                '`' => '◆',
                'a' => '▒',
                'b' => '␉',
                'c' => '␌',
                'd' => '␍',
                'e' => '␊',
                'f' => '°',
                'g' => '±',
                'h' => '␤',
                'i' => '␋',
                'j' => '┘',
                'k' => '┐',
                'l' => '┌',
                'm' => '└',
                'n' => '┼',
                'o' => '⎺',
                'p' => '⎻',
                'q' => '─',
                'r' => '⎼',
                's' => '⎽',
                't' => '├',
                'u' => '┤',
                'v' => '┴',
                'w' => '┬',
                'x' => '│',
                'y' => '≤',
                'z' => '≥',
                '{' => 'π',
                '|' => '≠',
                '}' => '£',
                '~' => '·',
                letter => letter,
            },
        }
    }
}
