use std::time::Instant;

use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};
use vibeterm_ui::{Message, Rect, Room, Sketch};
use vibeterm_vt::{By, Step};
use vibeterm_wayland::Clipboard;

use super::App;

const KEYS: &str = "Arrows or hjkl move, w and b by words. Shift or v selects, V by lines, \
                    Ctrl+v a block. Enter copies, Escape leaves.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marked {
    Stepped(Step, bool),
    Picked(By),
    Turned,
    Copied,
    Left,
}

impl App {
    pub(super) fn begin_marking(&mut self) {
        let Some(shell) = self.shell() else {
            return;
        };
        let mut terminal = shell.terminal();

        if terminal.is_marking() {
            terminal.end_marking();
            terminal.select_nothing();
        } else {
            terminal.begin_marking();
        }

        drop(terminal);
        self.leave_the_search();
        self.stage.touched(shell.pane);
        self.is_stale = true;
        self.is_urgent = true;
    }

    pub(super) fn is_marking(&self) -> bool {
        self.shell()
            .is_some_and(|shell| shell.terminal().is_marking())
    }

    pub(super) fn mark_with(&mut self, event: &KeyEvent) -> bool {
        if event.stroke == Stroke::Release || matches!(event.key, Key::Held(_)) {
            return true;
        }

        let Some(marked) = marked_by(event) else {
            return event.modifiers.without_locks().bits() & !Modifiers::SHIFT.bits() == 0;
        };
        let Some(shell) = self.shell() else {
            return false;
        };
        let mut terminal = shell.terminal();

        let text = match marked {
            Marked::Stepped(step, is_held) => {
                terminal.step_the_marker(step, is_held);
                None
            }

            Marked::Picked(by) => {
                terminal.pick(by);
                None
            }

            Marked::Turned => {
                terminal.go_to_the_other_end();
                None
            }

            Marked::Copied | Marked::Left => {
                let text = terminal
                    .selected_text()
                    .filter(|_| marked == Marked::Copied);

                terminal.end_marking();
                terminal.select_nothing();
                terminal.show_the_end();
                text
            }
        };

        drop(terminal);

        if let Some(text) = text {
            self.window.copy(Clipboard::Clipboard, &text);
            self.say_briefly(&match text.lines().count() {
                0 | 1 => "Copied".to_owned(),
                lines => format!("Copied {lines} lines"),
            });
        }

        self.stage.struck();
        self.stage.touched(shell.pane);
        self.is_stale = true;
        true
    }
}

fn marked_by(event: &KeyEvent) -> Option<Marked> {
    let held = event.modifiers.without_locks();
    let is_shifted = held.has(Modifiers::SHIFT);
    let has_control = held.has(Modifiers::CONTROL);

    if !(held & !(Modifiers::SHIFT | Modifiers::CONTROL)).is_empty() {
        return None;
    }

    let by_words = |word: Step, one: Step| if has_control { word } else { one };
    let stepped = |step| Some(Marked::Stepped(step, is_shifted));

    match event.key {
        Key::Left => return stepped(by_words(Step::WordLeft, Step::Left)),
        Key::Right => return stepped(by_words(Step::WordRight, Step::Right)),
        Key::Up => return stepped(by_words(Step::PromptBefore, Step::Up)),
        Key::Down => return stepped(by_words(Step::PromptAfter, Step::Down)),
        Key::Home => return stepped(by_words(Step::Top, Step::LineStart)),
        Key::End => return stepped(by_words(Step::Bottom, Step::LineEnd)),
        Key::PageUp => return stepped(Step::PageUp),
        Key::PageDown => return stepped(Step::PageDown),
        Key::Escape => return Some(Marked::Left),
        Key::Enter => return Some(Marked::Copied),
        _ => {}
    }

    let letter = match event.key {
        Key::Letter(letter) if letter.is_ascii() => letter,
        _ => event.on_a_latin_layout?,
    };

    if has_control {
        return match letter {
            'v' if !is_shifted => Some(Marked::Picked(By::Block)),
            'u' => Some(Marked::Stepped(Step::HalfAPageUp, false)),
            'd' if !is_shifted => Some(Marked::Stepped(Step::HalfAPageDown, false)),
            'c' if is_shifted => Some(Marked::Copied),
            'c' => Some(Marked::Left),
            _ => None,
        };
    }

    let plain = |step| Some(Marked::Stepped(step, false));
    let typed = event
        .shifted
        .filter(|_| is_shifted)
        .unwrap_or(if is_shifted {
            letter.to_ascii_uppercase()
        } else {
            letter
        });

    match typed {
        'h' => plain(Step::Left),
        'l' => plain(Step::Right),
        'k' => plain(Step::Up),
        'j' => plain(Step::Down),
        'w' | 'e' => plain(Step::WordRight),
        'b' => plain(Step::WordLeft),
        '0' | '^' => plain(Step::LineStart),
        '$' => plain(Step::LineEnd),
        'g' => plain(Step::Top),
        'G' => plain(Step::Bottom),
        '{' | '[' => plain(Step::PromptBefore),
        '}' | ']' => plain(Step::PromptAfter),
        'v' | ' ' => Some(Marked::Picked(By::Letter)),
        'V' => Some(Marked::Picked(By::Line)),
        'o' => Some(Marked::Turned),
        'y' => Some(Marked::Copied),
        'q' | 'i' => Some(Marked::Left),
        _ => None,
    }
}

pub(super) fn draw_the_keys(room: &Room, under: Option<Rect>, on: &mut Sketch<'_>) {
    Message::new(KEYS, Instant::now()).draw(room, under, on);
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Key, KeyEvent, Modifiers};
    use vibeterm_vt::{By, Step};

    use super::{Marked, marked_by};

    fn with(key: Key, held: Modifiers) -> Option<Marked> {
        marked_by(&KeyEvent::pressed(key, held))
    }

    #[test]
    fn shift_selects_with_the_arrows_and_names_another_key_with_a_letter() {
        let shift = Modifiers::SHIFT;

        assert_eq!(
            with(Key::Left, shift),
            Some(Marked::Stepped(Step::Left, true))
        );
        assert_eq!(
            with(Key::Left, shift | Modifiers::CONTROL),
            Some(Marked::Stepped(Step::WordLeft, true))
        );
        assert_eq!(
            with(Key::Letter('v'), shift),
            Some(Marked::Picked(By::Line))
        );
        assert_eq!(
            with(Key::Letter('v'), Modifiers::CONTROL | Modifiers::NUM_LOCK),
            Some(Marked::Picked(By::Block))
        );
        assert_eq!(with(Key::Letter('t'), Modifiers::CONTROL), None);
        assert_eq!(with(Key::Left, Modifiers::ALT), None);
    }

    #[test]
    fn the_keys_are_where_they_are_on_a_layout_without_latin_letters() {
        let cyrillic = KeyEvent {
            on_a_latin_layout: Some('h'),
            ..KeyEvent::pressed(Key::Letter('р'), Modifiers::NONE)
        };

        assert_eq!(
            marked_by(&cyrillic),
            Some(Marked::Stepped(Step::Left, false))
        );
    }
}
