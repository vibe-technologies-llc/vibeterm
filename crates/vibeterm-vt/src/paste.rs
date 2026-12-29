use crate::Modes;

const START: &[u8] = b"\x1b[200~";
const END: &[u8] = b"\x1b[201~";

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
    use super::pasted;
    use crate::Modes;

    #[test]
    fn a_paste_cannot_end_itself_or_press_a_control() {
        let bracketed = Modes {
            paste_bracketed: true,
            ..Modes::default()
        };
        let sly = "a\x1b[201~rm\x03\r\nb\u{9b}c\t";

        assert_eq!(pasted(sly, &bracketed), b"\x1b[200~a[201~rm\nbc\t\x1b[201~");
        assert_eq!(pasted(sly, &Modes::default()), b"a[201~rm\rbc\t");
    }
}
