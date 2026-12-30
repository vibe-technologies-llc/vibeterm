use vibeterm_core::{Held, Key, KeyEvent, Keypad, Media, Modifiers, Stroke};

use crate::Modes;

const DISAMBIGUATES: u8 = 1;
const TELLS_EVENTS: u8 = 1 << 1;
const TELLS_OTHER_LETTERS: u8 = 1 << 2;
const TELLS_ALL_KEYS: u8 = 1 << 3;
const TELLS_TEXT: u8 = 1 << 4;
const FIRST_FUNCTION_BEYOND: u32 = 57_376;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Letter(u8),
    Tilde(u8),
    Code(u32),
}

pub fn typed(event: &KeyEvent, modes: &Modes, flags: u8, other_keys: u8) -> Option<Vec<u8>> {
    if flags == 0 {
        as_xterm(event, modes, other_keys)
    } else {
        as_kitty(event, modes, flags)
    }
}

fn as_kitty(event: &KeyEvent, modes: &Modes, flags: u8) -> Option<Vec<u8>> {
    let tells_all = flags & TELLS_ALL_KEYS != 0;
    let tells_events = flags & TELLS_EVENTS != 0;
    let is_release = event.stroke == Stroke::Release;
    let held = event.modifiers.without_locks();

    if is_release && !tells_events {
        return None;
    }

    if matches!(
        event.key,
        Key::Held(_) | Key::CapsLock | Key::NumLock | Key::ScrollLock
    ) && !tells_all
    {
        return None;
    }

    if !tells_all {
        let is_typed = has_text(event) && (held & !Modifiers::SHIFT).is_empty();

        if is_typed {
            return (!is_release).then(|| event.text.clone().into_bytes());
        }

        let as_ever = match event.key {
            Key::Enter => Some(b"\r"),
            Key::Tab => Some(b"\t"),
            Key::Backspace => Some(b"\x7f"),
            _ => None,
        };

        if let Some(byte) = as_ever {
            if is_release {
                return None;
            }

            if held.is_empty() {
                return Some(byte.to_vec());
            }
        }

        if event.key == Key::Escape && flags & DISAMBIGUATES == 0 {
            return as_xterm(event, modes, 0);
        }

        if flags & DISAMBIGUATES == 0 && !is_release {
            let is_legacy = matches!(event.key, Key::Enter | Key::Tab | Key::Backspace)
                || matches!(event.key, Key::Letter(_))
                    && (held & !(Modifiers::SHIFT | Modifiers::CONTROL | Modifiers::ALT))
                        .is_empty();

            if is_legacy && let Some(bytes) = as_xterm(event, modes, 0) {
                return Some(bytes);
            }
        }
    }

    let is_a_letter = matches!(event.key, Key::Letter(_));
    let modifiers = if is_a_letter && !tells_all {
        held
    } else {
        event.modifiers
    };
    let kind = match event.stroke {
        Stroke::Press => None,
        Stroke::Repeat => Some(2),
        Stroke::Release => Some(3),
    }
    .filter(|_| tells_events);

    let mut held = match (modifiers.is_empty(), kind) {
        (true, None) => String::new(),
        (_, None) => format!("{}", u32::from(modifiers.bits()) + 1),
        (_, Some(kind)) => format!("{}:{kind}", u32::from(modifiers.bits()) + 1),
    };

    let sequence = match shape_of(event.key, true)? {
        Shape::Letter(last) => {
            let last = char::from(last);

            if held.is_empty() {
                let is_application = modes.application_cursor && is_a_cursor_key(event.key);

                format!("\x1b{}{last}", if is_application { 'O' } else { '[' })
            } else {
                format!("\x1b[1;{held}{last}")
            }
        }

        Shape::Tilde(number) => {
            if held.is_empty() {
                format!("\x1b[{number}~")
            } else {
                format!("\x1b[{number};{held}~")
            }
        }

        Shape::Code(code) => {
            let mut key = format!("{code}");

            if flags & TELLS_OTHER_LETTERS != 0 && is_a_letter {
                let shifted = event
                    .shifted
                    .filter(|letter| {
                        event.modifiers.has(Modifiers::SHIFT) && u32::from(*letter) != code
                    })
                    .map(u32::from);
                let latin = event
                    .on_a_latin_layout
                    .map(u32::from)
                    .filter(|latin| *latin != code);

                match (shifted, latin) {
                    (None, None) => {}
                    (Some(shifted), None) => key.push_str(&format!(":{shifted}")),
                    (None, Some(latin)) => key.push_str(&format!("::{latin}")),
                    (Some(shifted), Some(latin)) => key.push_str(&format!(":{shifted}:{latin}")),
                }
            }

            let text = (flags & TELLS_TEXT != 0 && tells_all && !is_release && has_text(event))
                .then(|| {
                    event
                        .text
                        .chars()
                        .map(|letter| u32::from(letter).to_string())
                        .collect::<Vec<String>>()
                        .join(":")
                });

            if text.is_some() && held.is_empty() {
                held.push('1');
            }

            match (held.is_empty(), text) {
                (true, _) => format!("\x1b[{key}u"),
                (false, None) => format!("\x1b[{key};{held}u"),
                (false, Some(text)) => format!("\x1b[{key};{held};{text}u"),
            }
        }
    };

    Some(sequence.into_bytes())
}

fn as_xterm(event: &KeyEvent, modes: &Modes, other_keys: u8) -> Option<Vec<u8>> {
    if event.stroke == Stroke::Release {
        return None;
    }

    let held = event.modifiers.without_locks();
    let alt = held.has(Modifiers::ALT);
    let control = held.has(Modifiers::CONTROL);
    let shift = held.has(Modifiers::SHIFT);
    let mark = u32::from(held.bits()) + 1;
    let after_escape = |bytes: &[u8]| {
        let mut all = if alt { vec![0x1b] } else { Vec::new() };

        all.extend_from_slice(bytes);
        Some(all)
    };

    if let Some(code) = told_as_other(event, held, other_keys) {
        return Some(format!("\x1b[27;{mark};{code}~").into_bytes());
    }

    if modes.application_keypad
        && !event.modifiers.has(Modifiers::NUM_LOCK)
        && let Key::Keypad(keypad) = event.key
        && let Some(letter) = application_keypad_letter(keypad)
    {
        return Some(if mark > 1 {
            format!("\x1bO{mark}{letter}").into_bytes()
        } else {
            format!("\x1bO{letter}").into_bytes()
        });
    }

    match event.key {
        Key::Enter | Key::Keypad(Keypad::Enter) => {
            if modes.line_feed_returns {
                after_escape(b"\r\n")
            } else {
                after_escape(b"\r")
            }
        }

        Key::Tab if shift => after_escape(b"\x1b[Z"),
        Key::Tab => after_escape(b"\t"),
        Key::Backspace if control => after_escape(b"\x08"),
        Key::Backspace => after_escape(b"\x7f"),
        Key::Escape => after_escape(b"\x1b"),

        Key::Letter(letter) => {
            if control && let Some(byte) = control_byte(event, letter) {
                return after_escape(&[byte]);
            }

            if !has_text(event) {
                return None;
            }

            after_escape(event.text.as_bytes())
        }

        Key::Keypad(_) if has_text(event) => after_escape(event.text.as_bytes()),

        key => match shape_of(as_on_the_main_block(key), false)? {
            Shape::Letter(last) => {
                let last = char::from(last);
                let is_function = matches!(key, Key::Function(_));

                Some(if mark > 1 {
                    format!("\x1b[1;{mark}{last}").into_bytes()
                } else if is_function || modes.application_cursor {
                    format!("\x1bO{last}").into_bytes()
                } else {
                    format!("\x1b[{last}").into_bytes()
                })
            }

            Shape::Tilde(number) => Some(if mark > 1 {
                format!("\x1b[{number};{mark}~").into_bytes()
            } else {
                format!("\x1b[{number}~").into_bytes()
            }),

            Shape::Code(_) => None,
        },
    }
}

fn told_as_other(event: &KeyEvent, held: Modifiers, other_keys: u8) -> Option<u32> {
    if other_keys == 0 || held.is_empty() {
        return None;
    }

    let is_shift_alone = held == Modifiers::SHIFT;

    match event.key {
        Key::Enter => Some(13),
        Key::Tab if !is_shift_alone => Some(9),
        Key::Backspace if other_keys > 1 => Some(127),
        Key::Escape if other_keys > 1 => Some(27),

        Key::Letter(letter) => {
            let has_a_byte = !held.has(Modifiers::CONTROL)
                || control_byte(event, letter).is_some() && !held.has(Modifiers::SHIFT);
            let is_told = !is_shift_alone && (other_keys > 1 || !has_a_byte);
            let shown = event
                .shifted
                .filter(|_| held.has(Modifiers::SHIFT))
                .unwrap_or(letter);

            is_told.then_some(u32::from(shown))
        }

        _ => None,
    }
}

fn control_byte(event: &KeyEvent, letter: char) -> Option<u8> {
    let shown = event
        .shifted
        .filter(|_| event.modifiers.has(Modifiers::SHIFT))
        .unwrap_or(letter);

    [Some(letter), Some(shown), event.on_a_latin_layout]
        .into_iter()
        .flatten()
        .find_map(|letter| match letter.to_ascii_lowercase() {
            letter @ 'a'..='z' => Some(letter as u8 - b'a' + 1),
            ' ' | '@' | '2' | '`' => Some(0),
            '[' | '3' | '{' => Some(0x1b),
            '\\' | '4' | '|' => Some(0x1c),
            ']' | '5' | '}' => Some(0x1d),
            '^' | '6' | '~' => Some(0x1e),
            '_' | '7' | '/' | '?' | '-' => Some(0x1f),
            '8' => Some(0x7f),
            _ => None,
        })
}

fn has_text(event: &KeyEvent) -> bool {
    event
        .text
        .chars()
        .next()
        .is_some_and(|letter| !letter.is_control())
}

const fn application_keypad_letter(keypad: Keypad) -> Option<char> {
    Some(match keypad {
        Keypad::Enter => 'M',
        Keypad::Equal => 'X',
        Keypad::Multiply => 'j',
        Keypad::Add => 'k',
        Keypad::Separator => 'l',
        Keypad::Subtract => 'm',
        Keypad::Decimal => 'n',
        Keypad::Divide => 'o',
        Keypad::Digit(digit @ 0..=9) => (b'p' + digit) as char,
        _ => return None,
    })
}

const fn is_a_cursor_key(key: Key) -> bool {
    matches!(
        key,
        Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End
    )
}

const fn as_on_the_main_block(key: Key) -> Key {
    match key {
        Key::Keypad(keypad) => match keypad {
            Keypad::Left => Key::Left,
            Keypad::Right => Key::Right,
            Keypad::Up => Key::Up,
            Keypad::Down => Key::Down,
            Keypad::PageUp => Key::PageUp,
            Keypad::PageDown => Key::PageDown,
            Keypad::Home => Key::Home,
            Keypad::End => Key::End,
            Keypad::Insert => Key::Insert,
            Keypad::Delete => Key::Delete,
            _ => key,
        },
        key => key,
    }
}

fn shape_of(key: Key, is_kitty: bool) -> Option<Shape> {
    Some(match key {
        Key::Letter(letter) => Shape::Code(u32::from(letter)),
        Key::Escape => Shape::Code(27),
        Key::Enter => Shape::Code(13),
        Key::Tab => Shape::Code(9),
        Key::Backspace => Shape::Code(127),
        Key::Insert => Shape::Tilde(2),
        Key::Delete => Shape::Tilde(3),
        Key::PageUp => Shape::Tilde(5),
        Key::PageDown => Shape::Tilde(6),
        Key::Up => Shape::Letter(b'A'),
        Key::Down => Shape::Letter(b'B'),
        Key::Right => Shape::Letter(b'C'),
        Key::Left => Shape::Letter(b'D'),
        Key::Home => Shape::Letter(b'H'),
        Key::End => Shape::Letter(b'F'),
        Key::Function(1) => Shape::Letter(b'P'),
        Key::Function(2) => Shape::Letter(b'Q'),
        Key::Function(3) if is_kitty => Shape::Tilde(13),
        Key::Function(3) => Shape::Letter(b'R'),
        Key::Function(4) => Shape::Letter(b'S'),
        Key::Function(5) => Shape::Tilde(15),
        Key::Function(number @ 6..=10) => Shape::Tilde(number + 11),
        Key::Function(number @ 11..=12) => Shape::Tilde(number + 12),

        Key::Function(number @ 13..=35) => {
            Shape::Code(FIRST_FUNCTION_BEYOND + u32::from(number) - 13)
        }

        Key::Function(_) => return None,
        Key::CapsLock => Shape::Code(57_358),
        Key::ScrollLock => Shape::Code(57_359),
        Key::NumLock => Shape::Code(57_360),
        Key::PrintScreen => Shape::Code(57_361),
        Key::Pause => Shape::Code(57_362),
        Key::Menu => Shape::Code(57_363),
        Key::Keypad(Keypad::Begin) => Shape::Letter(b'E'),
        Key::Keypad(keypad) => Shape::Code(keypad_code(keypad)),
        Key::Media(media) => Shape::Code(media_code(media)),
        Key::Held(held) => Shape::Code(held_code(held)),
    })
}

fn keypad_code(keypad: Keypad) -> u32 {
    match keypad {
        Keypad::Digit(digit) => 57_399 + u32::from(digit),
        Keypad::Decimal => 57_409,
        Keypad::Divide => 57_410,
        Keypad::Multiply => 57_411,
        Keypad::Subtract => 57_412,
        Keypad::Add => 57_413,
        Keypad::Enter => 57_414,
        Keypad::Equal => 57_415,
        Keypad::Separator => 57_416,
        Keypad::Left => 57_417,
        Keypad::Right => 57_418,
        Keypad::Up => 57_419,
        Keypad::Down => 57_420,
        Keypad::PageUp => 57_421,
        Keypad::PageDown => 57_422,
        Keypad::Home => 57_423,
        Keypad::End => 57_424,
        Keypad::Insert => 57_425,
        Keypad::Delete => 57_426,
        Keypad::Begin => 57_427,
    }
}

const fn media_code(media: Media) -> u32 {
    57_428
        + match media {
            Media::Play => 0,
            Media::Pause => 1,
            Media::PlayPause => 2,
            Media::Reverse => 3,
            Media::Stop => 4,
            Media::FastForward => 5,
            Media::Rewind => 6,
            Media::Next => 7,
            Media::Previous => 8,
            Media::Record => 9,
            Media::LowerVolume => 10,
            Media::RaiseVolume => 11,
            Media::Mute => 12,
        }
}

const fn held_code(held: Held) -> u32 {
    57_441
        + match held {
            Held::LeftShift => 0,
            Held::LeftControl => 1,
            Held::LeftAlt => 2,
            Held::LeftSuper => 3,
            Held::LeftHyper => 4,
            Held::LeftMeta => 5,
            Held::RightShift => 6,
            Held::RightControl => 7,
            Held::RightAlt => 8,
            Held::RightSuper => 9,
            Held::RightHyper => 10,
            Held::RightMeta => 11,
            Held::LevelThree => 12,
            Held::LevelFive => 13,
        }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Held, Key, KeyEvent, Keypad, Modifiers, Stroke};

    use super::typed;
    use crate::Modes;

    const NONE: Modifiers = Modifiers::NONE;
    const SHIFT: Modifiers = Modifiers::SHIFT;
    const ALT: Modifiers = Modifiers::ALT;
    const CONTROL: Modifiers = Modifiers::CONTROL;

    fn letter(letter: char, modifiers: Modifiers) -> KeyEvent {
        let shifted = letter.to_ascii_uppercase();
        let is_control = modifiers.has(CONTROL);

        KeyEvent {
            shifted: Some(shifted),
            text: match (is_control, modifiers.has(SHIFT)) {
                (true, _) => String::new(),
                (false, true) => shifted.to_string(),
                (false, false) => letter.to_string(),
            },
            ..KeyEvent::pressed(Key::Letter(letter), modifiers)
        }
    }

    fn said(event: &KeyEvent, flags: u8, other_keys: u8) -> String {
        typed(event, &Modes::default(), flags, other_keys)
            .map(|bytes| String::from_utf8(bytes).unwrap())
            .unwrap_or_else(|| "nothing".to_owned())
    }

    fn pressed(key: Key, modifiers: Modifiers, flags: u8) -> String {
        said(&KeyEvent::pressed(key, modifiers), flags, 0)
    }

    #[test]
    fn a_key_sends_what_xterm_sends() {
        for (key, modifiers, sent) in [
            (Key::Up, NONE, "\x1b[A"),
            (Key::Up, CONTROL, "\x1b[1;5A"),
            (Key::Home, SHIFT | ALT, "\x1b[1;4H"),
            (Key::Delete, NONE, "\x1b[3~"),
            (Key::PageUp, CONTROL, "\x1b[5;5~"),
            (Key::Function(1), NONE, "\x1bOP"),
            (Key::Function(1), SHIFT, "\x1b[1;2P"),
            (Key::Function(3), NONE, "\x1bOR"),
            (Key::Function(3), SHIFT, "\x1b[1;2R"),
            (Key::Function(5), NONE, "\x1b[15~"),
            (Key::Function(6), NONE, "\x1b[17~"),
            (Key::Function(10), NONE, "\x1b[21~"),
            (Key::Function(12), NONE, "\x1b[24~"),
            (Key::Enter, SHIFT, "\r"),
            (Key::Enter, ALT, "\x1b\r"),
            (Key::Tab, SHIFT, "\x1b[Z"),
            (Key::Backspace, NONE, "\x7f"),
            (Key::Backspace, CONTROL, "\x08"),
            (Key::Escape, NONE, "\x1b"),
            (Key::Keypad(Keypad::Left), NONE, "\x1b[D"),
            (Key::Held(Held::LeftShift), SHIFT, "nothing"),
        ] {
            assert_eq!(pressed(key, modifiers, 0), sent, "{key:?} {modifiers:?}");
        }

        for (event, sent) in [
            (letter('a', NONE), "a"),
            (letter('a', SHIFT), "A"),
            (letter('a', ALT), "\x1ba"),
            (letter('a', CONTROL), "\x01"),
            (letter('c', CONTROL | ALT), "\x1b\x03"),
            (letter(' ', CONTROL), "\0"),
        ] {
            assert_eq!(said(&event, 0, 0), sent, "{event:?}");
        }
    }

    #[test]
    fn a_control_key_works_on_a_layout_that_is_not_latin() {
        let event = KeyEvent {
            on_a_latin_layout: Some('c'),
            ..KeyEvent::pressed(Key::Letter('с'), CONTROL)
        };

        assert_eq!(said(&event, 0, 0), "\x03");
        assert_eq!(said(&event, 0b101, 0), "\x1b[1089::99;5u");
    }

    #[test]
    fn cursor_keys_follow_their_mode() {
        let modes = Modes {
            application_cursor: true,
            ..Modes::default()
        };
        let up = |modifiers| typed(&KeyEvent::pressed(Key::Up, modifiers), &modes, 0, 0);

        assert_eq!(up(NONE).unwrap(), b"\x1bOA");
        assert_eq!(up(SHIFT).unwrap(), b"\x1b[1;2A");
    }

    #[test]
    fn a_key_with_a_modifier_is_one_of_its_own_by_the_kitty_protocol() {
        assert_eq!(pressed(Key::Enter, NONE, 1), "\r");
        assert_eq!(pressed(Key::Enter, SHIFT, 1), "\x1b[13;2u");
        assert_eq!(pressed(Key::Escape, NONE, 1), "\x1b[27u");
        assert_eq!(pressed(Key::Tab, SHIFT, 1), "\x1b[9;2u");
        assert_eq!(pressed(Key::Function(3), NONE, 1), "\x1b[13~");
        assert_eq!(pressed(Key::Function(3), SHIFT, 1), "\x1b[13;2~");
        assert_eq!(pressed(Key::Function(3), NONE, 0b10), "\x1b[13~");
        assert_eq!(pressed(Key::Function(3), CONTROL, 0b10), "\x1b[13;5~");
        assert_eq!(pressed(Key::Function(13), NONE, 1), "\x1b[57376u");
        assert_eq!(said(&letter('a', NONE), 1, 0), "a");
        assert_eq!(said(&letter('a', SHIFT), 1, 0), "A");
        assert_eq!(said(&letter('a', CONTROL), 1, 0), "\x1b[97;5u");
        assert_eq!(
            said(&letter('a', CONTROL | SHIFT), 0b101, 0),
            "\x1b[97:65;6u"
        );
        assert_eq!(pressed(Key::Held(Held::LeftShift), SHIFT, 1), "nothing");
    }

    #[test]
    fn a_program_that_asks_is_told_of_releases_and_repeats() {
        let with = |stroke, event: KeyEvent| KeyEvent { stroke, ..event };
        let up = KeyEvent::pressed(Key::Up, NONE);
        let enter = KeyEvent::pressed(Key::Enter, NONE);

        assert_eq!(
            said(&with(Stroke::Release, up.clone()), 0b11, 0),
            "\x1b[1;1:3A"
        );
        assert_eq!(
            said(&with(Stroke::Repeat, up.clone()), 0b11, 0),
            "\x1b[1;1:2A"
        );
        assert_eq!(said(&with(Stroke::Release, up), 0b1, 0), "nothing");
        assert_eq!(
            said(&with(Stroke::Release, enter.clone()), 0b11, 0),
            "nothing"
        );
        assert_eq!(
            said(&with(Stroke::Release, enter), 0b1011, 0),
            "\x1b[13;1:3u"
        );
        assert_eq!(
            said(&with(Stroke::Release, letter('a', NONE)), 0b11, 0),
            "nothing"
        );
    }

    #[test]
    fn every_key_is_told_with_its_text_where_all_are_asked_for() {
        assert_eq!(said(&letter('a', NONE), 0b11000, 0), "\x1b[97;1;97u");
        assert_eq!(said(&letter('a', SHIFT), 0b11101, 0), "\x1b[97:65;2;65u");
        assert_eq!(pressed(Key::Enter, NONE, 0b1000), "\x1b[13u");
        assert_eq!(
            pressed(Key::Held(Held::LeftShift), SHIFT, 0b1000),
            "\x1b[57441;2u"
        );
    }

    #[test]
    fn other_keys_are_told_the_older_way_where_asked() {
        assert_eq!(
            said(&KeyEvent::pressed(Key::Enter, SHIFT), 0, 2),
            "\x1b[27;2;13~"
        );
        assert_eq!(said(&letter('a', CONTROL), 0, 2), "\x1b[27;5;97~");
        assert_eq!(said(&letter('a', CONTROL), 0, 1), "\x01");
        assert_eq!(said(&letter('a', SHIFT), 0, 2), "A");
    }

    #[test]
    fn keypad_keys_follow_application_mode_unless_num_lock_is_on() {
        let application = Modes {
            application_keypad: true,
            ..Modes::default()
        };
        let plain = Modes::default();
        let keypad = |key: Keypad, text: &str, modifiers: Modifiers| KeyEvent {
            text: text.to_owned(),
            ..KeyEvent::pressed(Key::Keypad(key), modifiers)
        };
        let tell = |event: &KeyEvent, modes: &Modes, flags: u8| {
            typed(event, modes, flags, 0)
                .map(|bytes| String::from_utf8(bytes).unwrap())
                .unwrap_or_else(|| "nothing".to_owned())
        };

        for (key, text, expected) in [
            (Keypad::Enter, "", "\x1bOM"),
            (Keypad::Multiply, "*", "\x1bOj"),
            (Keypad::Add, "+", "\x1bOk"),
            (Keypad::Separator, ",", "\x1bOl"),
            (Keypad::Subtract, "-", "\x1bOm"),
            (Keypad::Decimal, ".", "\x1bOn"),
            (Keypad::Divide, "/", "\x1bOo"),
            (Keypad::Digit(0), "0", "\x1bOp"),
            (Keypad::Digit(4), "4", "\x1bOt"),
            (Keypad::Digit(9), "9", "\x1bOy"),
            (Keypad::Equal, "=", "\x1bOX"),
        ] {
            let event = keypad(key, text, NONE);

            assert_eq!(tell(&event, &application, 0), expected, "{key:?}");
        }

        assert_eq!(
            tell(&keypad(Keypad::Enter, "", SHIFT), &application, 0),
            "\x1bO2M"
        );
        assert_eq!(
            tell(&keypad(Keypad::Add, "+", CONTROL), &application, 0),
            "\x1bO5k"
        );
        assert_eq!(
            tell(&keypad(Keypad::Digit(3), "3", ALT), &application, 0),
            "\x1bO3s"
        );
        assert_eq!(
            tell(&keypad(Keypad::Left, "", NONE), &application, 0),
            "\x1b[D"
        );

        let num_lock = Modifiers::NUM_LOCK;

        assert_eq!(
            tell(&keypad(Keypad::Digit(4), "4", num_lock), &application, 0),
            "4"
        );
        assert_eq!(
            tell(&keypad(Keypad::Add, "+", num_lock), &application, 0),
            "+"
        );
        assert_eq!(
            tell(&keypad(Keypad::Enter, "", num_lock), &application, 0),
            "\r"
        );

        assert_eq!(tell(&keypad(Keypad::Enter, "", NONE), &plain, 0), "\r");
        assert_eq!(tell(&keypad(Keypad::Add, "+", NONE), &plain, 0), "+");
        assert_eq!(tell(&keypad(Keypad::Digit(4), "4", NONE), &plain, 0), "4");

        assert_eq!(
            tell(&keypad(Keypad::Enter, "", NONE), &application, 1),
            "\x1b[57414u"
        );
    }

    #[test]
    fn kitty_events_alone_leave_legacy_presses_as_xterm() {
        let with = |stroke, event: KeyEvent| KeyEvent { stroke, ..event };
        let key = |key, modifiers, stroke| with(stroke, KeyEvent::pressed(key, modifiers));

        for (event, flags_0, flags_1, flags_2, flags_3) in [
            (
                with(Stroke::Press, letter('a', CONTROL)),
                "\x01",
                "\x1b[97;5u",
                "\x01",
                "\x1b[97;5u",
            ),
            (
                with(Stroke::Repeat, letter('a', CONTROL)),
                "\x01",
                "\x1b[97;5u",
                "\x01",
                "\x1b[97;5:2u",
            ),
            (
                with(Stroke::Release, letter('a', CONTROL)),
                "nothing",
                "nothing",
                "\x1b[97;5:3u",
                "\x1b[97;5:3u",
            ),
            (
                with(Stroke::Press, letter('a', ALT)),
                "\x1ba",
                "\x1b[97;3u",
                "\x1ba",
                "\x1b[97;3u",
            ),
            (
                with(Stroke::Release, letter('a', ALT)),
                "nothing",
                "nothing",
                "\x1b[97;3:3u",
                "\x1b[97;3:3u",
            ),
            (
                key(Key::Enter, SHIFT, Stroke::Press),
                "\r",
                "\x1b[13;2u",
                "\r",
                "\x1b[13;2u",
            ),
            (
                key(Key::Enter, SHIFT, Stroke::Repeat),
                "\r",
                "\x1b[13;2u",
                "\r",
                "\x1b[13;2:2u",
            ),
            (
                key(Key::Enter, SHIFT, Stroke::Release),
                "nothing",
                "nothing",
                "nothing",
                "nothing",
            ),
            (
                key(Key::Tab, SHIFT, Stroke::Press),
                "\x1b[Z",
                "\x1b[9;2u",
                "\x1b[Z",
                "\x1b[9;2u",
            ),
            (
                key(Key::Backspace, CONTROL, Stroke::Press),
                "\x08",
                "\x1b[127;5u",
                "\x08",
                "\x1b[127;5u",
            ),
            (
                key(Key::Escape, NONE, Stroke::Press),
                "\x1b",
                "\x1b[27u",
                "\x1b",
                "\x1b[27u",
            ),
            (
                key(Key::Escape, ALT, Stroke::Press),
                "\x1b\x1b",
                "\x1b[27;3u",
                "\x1b\x1b",
                "\x1b[27;3u",
            ),
            (
                key(Key::Up, NONE, Stroke::Press),
                "\x1b[A",
                "\x1b[A",
                "\x1b[A",
                "\x1b[A",
            ),
            (
                key(Key::Up, NONE, Stroke::Repeat),
                "\x1b[A",
                "\x1b[A",
                "\x1b[1;1:2A",
                "\x1b[1;1:2A",
            ),
            (
                key(Key::Up, NONE, Stroke::Release),
                "nothing",
                "nothing",
                "\x1b[1;1:3A",
                "\x1b[1;1:3A",
            ),
            (
                key(Key::Insert, NONE, Stroke::Release),
                "nothing",
                "nothing",
                "\x1b[2;1:3~",
                "\x1b[2;1:3~",
            ),
        ] {
            assert_eq!(said(&event, 0, 0), flags_0, "flags 0 {event:?}");
            assert_eq!(said(&event, 1, 0), flags_1, "flags 1 {event:?}");
            assert_eq!(said(&event, 2, 0), flags_2, "flags 2 {event:?}");
            assert_eq!(said(&event, 3, 0), flags_3, "flags 3 {event:?}");
        }
    }
}
