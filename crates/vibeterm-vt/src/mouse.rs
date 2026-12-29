use vibeterm_core::{Modifiers, Position};

use crate::{Modes, MouseEncoding, MouseTracking};

const RELEASED: u8 = 3;
const MOVED: u8 = 32;
const FIRST_BYTE: u32 = 33;
const LAST_BYTE: u32 = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Middle,
    Right,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
    Back,
    Forward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseAction {
    Press(Button),
    Release(Button),
    Move(Option<Button>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseEvent {
    pub action: MouseAction,
    pub at: Position,
    pub x: u32,
    pub y: u32,
    pub modifiers: Modifiers,
}

impl Button {
    const fn code(self) -> u8 {
        match self {
            Self::Left => 0,
            Self::Middle => 1,
            Self::Right => 2,
            Self::WheelUp => 64,
            Self::WheelDown => 65,
            Self::WheelLeft => 66,
            Self::WheelRight => 67,
            Self::Back => 128,
            Self::Forward => 129,
        }
    }
}

pub fn reported(event: &MouseEvent, modes: &Modes) -> Option<Vec<u8>> {
    let is_told = match (modes.mouse, event.action) {
        (MouseTracking::Off, _) => false,
        (MouseTracking::PressesAlone, action) => matches!(action, MouseAction::Press(_)),
        (MouseTracking::Presses, action) => !matches!(action, MouseAction::Move(_)),
        (MouseTracking::Drags, action) => action != MouseAction::Move(None),
        (MouseTracking::Motion, _) => true,
    };

    if !is_told {
        return None;
    }

    let is_release = matches!(event.action, MouseAction::Release(_));
    let by_bytes = matches!(
        modes.mouse_encoding,
        MouseEncoding::Bytes | MouseEncoding::Urxvt
    );

    let button = match event.action {
        MouseAction::Release(_) if by_bytes => RELEASED,
        MouseAction::Press(button) | MouseAction::Release(button) => button.code(),
        MouseAction::Move(button) => MOVED + button.map_or(RELEASED, Button::code),
    };
    let held = if modes.mouse == MouseTracking::PressesAlone {
        0
    } else {
        [
            (Modifiers::SHIFT, 4),
            (Modifiers::ALT, 8),
            (Modifiers::CONTROL, 16),
        ]
        .into_iter()
        .filter(|(modifier, _)| event.modifiers.has(*modifier))
        .map(|(_, code)| code)
        .sum()
    };

    let code = u32::from(button) + held;

    let column = u32::from(event.at.column) + 1;
    let row = u32::from(event.at.row) + 1;
    let end = if is_release { 'm' } else { 'M' };

    match modes.mouse_encoding {
        MouseEncoding::Sgr => Some(format!("\x1b[<{code};{column};{row}{end}").into_bytes()),

        MouseEncoding::SgrPixels => {
            Some(format!("\x1b[<{code};{};{}{end}", event.x + 1, event.y + 1).into_bytes())
        }

        MouseEncoding::Urxvt => {
            Some(format!("\x1b[{};{column};{row}M", code + FIRST_BYTE - 1).into_bytes())
        }

        MouseEncoding::Bytes => {
            let mut bytes = b"\x1b[M".to_vec();

            for value in [
                code + FIRST_BYTE - 1,
                column + FIRST_BYTE - 1,
                row + FIRST_BYTE - 1,
            ] {
                bytes.push(u8::try_from(value).ok().filter(|_| value <= LAST_BYTE)?);
            }

            Some(bytes)
        }
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Modifiers, Position};

    use super::{Button, MouseAction, MouseEvent, reported};
    use crate::{Modes, MouseEncoding, MouseTracking};

    fn told(action: MouseAction, mouse: MouseTracking, encoding: MouseEncoding) -> Option<String> {
        let event = MouseEvent {
            action,
            at: Position { row: 4, column: 9 },
            x: 95,
            y: 88,
            modifiers: Modifiers::CONTROL,
        };
        let modes = Modes {
            mouse,
            mouse_encoding: encoding,
            ..Modes::default()
        };

        reported(&event, &modes).map(|bytes| String::from_utf8(bytes).unwrap())
    }

    #[test]
    fn each_encoding_says_the_same_press() {
        let press = MouseAction::Press(Button::Left);
        let tell = |encoding| told(press, MouseTracking::Presses, encoding).unwrap();

        assert_eq!(tell(MouseEncoding::Sgr), "\x1b[<16;10;5M");
        assert_eq!(tell(MouseEncoding::SgrPixels), "\x1b[<16;96;89M");
        assert_eq!(tell(MouseEncoding::Urxvt), "\x1b[48;10;5M");
        assert_eq!(tell(MouseEncoding::Bytes), "\x1b[M0*%");
    }

    #[test]
    fn a_program_is_told_only_what_it_asked_for() {
        let is_told = |action, mouse| told(action, mouse, MouseEncoding::Sgr).is_some();
        let release = MouseAction::Release(Button::Left);
        let drag = MouseAction::Move(Some(Button::Left));
        let hover = MouseAction::Move(None);

        assert!(!is_told(release, MouseTracking::Off));
        assert!(!is_told(release, MouseTracking::PressesAlone));
        assert!(is_told(release, MouseTracking::Presses));
        assert!(!is_told(drag, MouseTracking::Presses));
        assert!(is_told(drag, MouseTracking::Drags));
        assert!(!is_told(hover, MouseTracking::Drags));
        assert!(is_told(hover, MouseTracking::Motion));
    }
}
