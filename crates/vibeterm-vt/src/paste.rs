use crate::Modes;

const START: &[u8] = b"\x1b[200~";
const END: &[u8] = b"\x1b[201~";
const FLAG: char = '\u{1f3f4}';

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pasting {
    pub lines: usize,
    pub runs_at_once: bool,
    pub hides: usize,
}

impl Pasting {
    pub fn of(text: &str, modes: &Modes) -> Self {
        let has_ends = text.contains(['\n', '\r']);

        Self {
            lines: text.lines().count(),
            runs_at_once: has_ends && !modes.paste_bracketed,
            hides: hidden_in(text).count(),
        }
    }

    pub fn is_risky(&self) -> bool {
        self.runs_at_once || self.hides > 0
    }
}

pub fn laid_bare(line: &str) -> String {
    let mut hidden = hidden_in(line).peekable();
    let mut shown = String::with_capacity(line.len());

    for (place, letter) in line.char_indices() {
        if hidden.next_if_eq(&place).is_some() {
            shown.push_str(&format!("‹{:X}›", u32::from(letter)));
        } else if letter == '\t' {
            shown.push_str("    ");
        } else {
            shown.push(letter);
        }
    }

    shown
}

fn hidden_in(text: &str) -> impl Iterator<Item = usize> {
    let is_written_leftward = text.chars().any(goes_leftward);
    let mut flag_ends_at = 0;
    let mut before = '\n';

    text.char_indices().filter_map(move |(place, letter)| {
        if letter == FLAG {
            flag_ends_at = place + length_of_a_flag(&text[place..]);
        }

        let left = std::mem::replace(&mut before, letter);
        let next = || text[place + letter.len_utf8()..].chars().next();

        let is_hidden = match letter {
            '\t' | '\n' | '\r' => false,

            '\u{200c}' | '\u{200d}' => {
                let is_joined = |beside: char| !beside.is_ascii() && !is_silent(beside);

                !(is_joined(left) || left == '\u{fe0f}') || !next().is_some_and(is_joined)
            }

            '\u{200e}' | '\u{200f}' | '\u{61c}' => !is_written_leftward || is_silent(left),

            '\u{fe0e}' | '\u{fe0f}' => {
                is_silent(left) || left.is_ascii() && !matches!(left, '0'..='9' | '#' | '*')
            }

            '\u{fe00}'..='\u{fe02}' | '\u{e0100}'..='\u{e01ef}' => !is_an_ideograph(left),
            '\u{e0000}'..='\u{e007f}' => place >= flag_ends_at,
            letter => letter.is_control() || is_silent(letter),
        };

        is_hidden.then_some(place)
    })
}

fn length_of_a_flag(text: &str) -> usize {
    const FLAGS: [&str; 3] = [
        "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
        "🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
        "🏴\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}",
    ];

    FLAGS
        .iter()
        .find(|flag| text.starts_with(**flag))
        .map_or(0, |flag| flag.len())
}

const fn goes_leftward(letter: char) -> bool {
    matches!(
        letter,
        '\u{590}'..='\u{61b}' | '\u{61d}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}'
    )
}

const fn is_an_ideograph(letter: char) -> bool {
    matches!(
        letter,
        '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}'
    )
}

const fn is_silent(letter: char) -> bool {
    matches!(
        letter,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{17b4}'
            | '\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fffb}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

pub fn pasted(text: &str, modes: &Modes) -> Vec<u8> {
    let unified = text.replace("\r\n", "\n").replace('\r', "\n");
    let harmless = unified
        .chars()
        .filter(|letter| matches!(letter, '\t' | '\n') || !letter.is_control());

    if modes.paste_bracketed {
        let mut bytes = START.to_vec();

        bytes.extend_from_slice(harmless.collect::<String>().as_bytes());
        bytes.extend_from_slice(END);
        bytes
    } else {
        harmless
            .map(|letter| if letter == '\n' { '\r' } else { letter })
            .collect::<String>()
            .into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::{Pasting, laid_bare, pasted};
    use crate::Modes;

    fn bracketed() -> Modes {
        Modes {
            paste_bracketed: true,
            ..Modes::default()
        }
    }

    #[test]
    fn a_paste_cannot_end_itself_or_press_a_control() {
        let sly = "a\x1b[201~rm\x03\r\nb\u{9b}c\t";

        assert_eq!(
            pasted(sly, &bracketed()),
            b"\x1b[200~a[201~rm\nbc\t\x1b[201~"
        );
        assert_eq!(pasted(sly, &Modes::default()), b"a[201~rm\rbc\t");
    }

    #[test]
    fn a_paste_that_would_run_at_once_or_hides_something_is_risky() {
        let risky = |text: &str, modes: &Modes| -> bool { Pasting::of(text, modes).is_risky() };

        assert!(risky("ls\n", &Modes::default()));
        assert!(risky("one\r\ntwo", &Modes::default()));
        assert!(!risky("one\ntwo\n", &bracketed()));
        assert!(!risky("ls -l\t~", &Modes::default()));

        for sly in [
            "ls\x1b[201~",
            "a\u{202e}b",
            "a\u{2066}b",
            "a\u{e0041}b",
            "a\u{9b}b",
            "a\u{200b}b",
            "🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e0067}\u{e0067}\u{e007f}",
            "🏴\u{e0067}\u{e0062}\u{e007f}\u{e0041}",
            "👍\u{fe0f}\u{fe01}\u{fe02}",
            "l\u{fe01}s\u{fe0f}",
            "l\u{200d}s",
            "ls\u{200e}",
            "שלום\u{200e}\u{200f}\u{200e}",
            "a\u{fff9}b",
            "a\u{180b}b",
            "a\u{1d173}b",
            "a\u{61c}b",
        ] {
            assert!(risky(sly, &bracketed()), "{sly:?}");
        }
    }

    #[test]
    fn text_as_people_write_it_hides_nothing() {
        for plain in [
            "שלום \u{200f}עולם",
            "👩\u{200d}🚀 👁\u{fe0f}\u{200d}🗨\u{fe0f} 1\u{fe0f}\u{20e3} ☎\u{fe0e}",
            "葛\u{e0100}城 می\u{200c}خواهم क\u{94d}\u{200d}ष",
            "🏴\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
        ] {
            assert_eq!(Pasting::of(plain, &bracketed()).hides, 0, "{plain:?}");
        }
    }

    #[test]
    fn what_is_hidden_is_shown_by_its_number() {
        assert_eq!(laid_bare("a\u{202e}b\x1b\tc"), "a‹202E›b‹1B›    c");
    }
}
