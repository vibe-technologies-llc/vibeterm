use std::mem;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseTracking {
    #[default]
    Off,
    PressesAlone,
    Presses,
    Drags,
    Motion,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseEncoding {
    #[default]
    Bytes,
    Sgr,
    Urxvt,
    SgrPixels,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Modes {
    pub application_cursor: bool,
    pub application_keypad: bool,
    pub inverse_screen: bool,
    pub origin: bool,
    pub wraps: bool,
    pub wraps_back: bool,
    pub wraps_back_over_any_row: bool,
    pub cursor_blinks: bool,
    pub cursor_shows: bool,
    pub side_margins: bool,
    pub inserts: bool,
    pub line_feed_returns: bool,
    pub focus_told: bool,
    pub alternate_scroll: bool,
    pub paste_bracketed: bool,
    pub synchronized: bool,
    pub by_grapheme: bool,
    pub appearance_told: bool,
    pub resize_told: bool,
    pub mouse: MouseTracking,
    pub mouse_encoding: MouseEncoding,
}

impl Default for Modes {
    fn default() -> Self {
        Self {
            application_cursor: false,
            application_keypad: false,
            inverse_screen: false,
            origin: false,
            wraps: true,
            wraps_back: false,
            wraps_back_over_any_row: false,
            cursor_blinks: false,
            cursor_shows: true,
            side_margins: false,
            inserts: false,
            line_feed_returns: false,
            focus_told: false,
            alternate_scroll: true,
            paste_bracketed: false,
            synchronized: false,
            by_grapheme: false,
            appearance_told: false,
            resize_told: false,
            mouse: MouseTracking::Off,
            mouse_encoding: MouseEncoding::Bytes,
        }
    }
}

impl Modes {
    pub fn is_on(&self, number: u16) -> Option<bool> {
        if let Some(tracking) = tracking_of(number) {
            return Some(self.mouse == tracking);
        }

        if let Some(encoding) = encoding_of(number) {
            return Some(self.mouse_encoding == encoding);
        }

        let mut copy = *self;

        copy.flag(number).map(|flag| *flag)
    }

    pub fn set(&mut self, number: u16, on: bool) -> bool {
        if let Some(tracking) = tracking_of(number) {
            if on {
                self.mouse = tracking;
            } else if self.mouse == tracking {
                self.mouse = MouseTracking::Off;
            }

            return true;
        }

        if let Some(encoding) = encoding_of(number) {
            if on {
                self.mouse_encoding = encoding;
            } else if self.mouse_encoding == encoding {
                self.mouse_encoding = MouseEncoding::Bytes;
            }

            return true;
        }

        self.flag(number)
            .map(|flag| mem::replace(flag, on))
            .is_some()
    }

    fn flag(&mut self, number: u16) -> Option<&mut bool> {
        Some(match number {
            1 => &mut self.application_cursor,
            5 => &mut self.inverse_screen,
            6 => &mut self.origin,
            7 => &mut self.wraps,
            12 => &mut self.cursor_blinks,
            25 => &mut self.cursor_shows,
            45 => &mut self.wraps_back,
            1045 => &mut self.wraps_back_over_any_row,
            66 => &mut self.application_keypad,
            69 => &mut self.side_margins,
            1004 => &mut self.focus_told,
            1007 => &mut self.alternate_scroll,
            2004 => &mut self.paste_bracketed,
            2026 => &mut self.synchronized,
            2027 => &mut self.by_grapheme,
            2031 => &mut self.appearance_told,
            2048 => &mut self.resize_told,
            _ => return None,
        })
    }
}

fn tracking_of(number: u16) -> Option<MouseTracking> {
    match number {
        9 => Some(MouseTracking::PressesAlone),
        1000 => Some(MouseTracking::Presses),
        1002 => Some(MouseTracking::Drags),
        1003 => Some(MouseTracking::Motion),
        _ => None,
    }
}

fn encoding_of(number: u16) -> Option<MouseEncoding> {
    match number {
        1006 => Some(MouseEncoding::Sgr),
        1015 => Some(MouseEncoding::Urxvt),
        1016 => Some(MouseEncoding::SgrPixels),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{Modes, MouseTracking};

    #[test]
    fn turning_off_one_mouse_tracking_mode_leaves_another_on() {
        let mut modes = Modes::default();

        assert!(modes.set(1002, true));
        assert!(modes.set(1003, false));
        assert_eq!(modes.mouse, MouseTracking::Drags);
        assert_eq!(modes.is_on(1002), Some(true));
        assert_eq!(modes.is_on(1003), Some(false));

        assert!(modes.set(1002, false));
        assert_eq!(modes.mouse, MouseTracking::Off);
        assert_eq!(modes.is_on(1002), Some(false));
    }

    #[test]
    fn mouse_tracking_modes_set_and_unset_in_either_order() {
        let mut modes = Modes::default();

        modes.set(1003, true);
        modes.set(1002, true);
        modes.set(1003, false);

        assert_eq!(modes.mouse, MouseTracking::Drags);
        assert_eq!(modes.is_on(1002), Some(true));
        assert_eq!(modes.is_on(1003), Some(false));

        modes.set(1003, true);
        modes.set(1002, false);

        assert_eq!(modes.mouse, MouseTracking::Motion);
        assert_eq!(modes.is_on(1003), Some(true));
        assert_eq!(modes.is_on(1002), Some(false));

        modes.set(1003, false);

        assert_eq!(modes.mouse, MouseTracking::Off);
        assert_eq!(modes.is_on(1003), Some(false));
    }
}
