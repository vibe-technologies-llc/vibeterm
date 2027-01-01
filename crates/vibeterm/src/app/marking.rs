use std::{mem, sync::Arc, time::Instant};

use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};
use vibeterm_ui::Message;
use vibeterm_vt::{By, Sought, Step};
use vibeterm_wayland::Clipboard;

use super::{App, Searching};
use crate::shell::Shell;

const KEYS: &str = "Arrows or hjkl move, w and b by words. Shift or v selects, V by lines, \
                    Ctrl+v a block, / ? n N search. Enter copies, Escape leaves.";

#[derive(Debug, Default)]
pub(super) struct MarkSearch {
    pub typing: Option<bool>,
    awaited: Vec<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marked {
    Stepped(Step, bool),
    Picked(By),
    Turned,
    Copied,
    Left,
    Sought(bool),
    SoughtAgain(bool),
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
        shell.terminal().stop_searching();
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
            return is_for_marking(event);
        };
        let Some(shell) = self.shell() else {
            return false;
        };

        match marked {
            Marked::Sought(is_forward) => self.seek_from_the_marker(&shell, is_forward),
            Marked::SoughtAgain(is_turned) => self.seek_again(shell.clone(), is_turned),

            _ => self.change_what_is_marked(&shell, marked),
        }

        self.stage.struck();
        self.stage.touched(shell.pane);
        self.is_stale = true;
        true
    }

    fn change_what_is_marked(&mut self, shell: &Shell, marked: Marked) {
        if matches!(marked, Marked::Copied | Marked::Left) {
            self.leave_the_search();
        }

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
                terminal.stop_searching();
                terminal.select_nothing();
                terminal.show_the_end();
                text
            }

            Marked::Sought(_) | Marked::SoughtAgain(_) => None,
        };

        drop(terminal);

        if let Some(text) = text {
            self.window.copy(Clipboard::Clipboard, &text);
            self.say_briefly(&match text.lines().count() {
                0 | 1 => "Copied".to_owned(),
                lines => format!("Copied {lines} lines"),
            });
        }
    }

    fn seek_from_the_marker(&mut self, shell: &Shell, is_forward: bool) {
        shell.terminal().seek_from_the_marker();
        self.show_the_search_field(None);
        self.mark_search = MarkSearch {
            typing: Some(is_forward),
            awaited: Vec::new(),
        };
    }

    pub(super) fn seek_what_was_typed(&mut self, is_forward: bool) {
        let typed = self.search.as_ref().map(|search| search.field.text.clone());
        let (Some(shell), Some(typed)) = (self.shell(), typed) else {
            self.leave_the_search();
            return;
        };

        self.mark_search.typing = None;
        self.search = None;
        self.look_at_the_chrome();
        self.stage.touched(shell.pane);
        self.is_stale = true;

        let sought = if typed.is_empty() {
            shell.terminal().what_is_sought().map(|sought| Sought {
                is_forward,
                ..sought
            })
        } else {
            Some(Sought {
                wanted: typed.clone(),
                options: self.search_options,
                is_forward,
            })
        };
        let Some(sought) = sought else {
            return;
        };

        shell.terminal().remember_what_is_sought(sought.clone());

        if typed.is_empty() {
            self.search_anew(shell, sought, is_forward);
        } else if self.is_awaiting_matches_of(&shell) {
            self.mark_search.awaited.push(is_forward);
        } else {
            shell.terminal().go_to_a_match(is_forward);
        }
    }

    fn seek_again(&mut self, shell: Arc<Shell>, is_turned: bool) {
        let Some(sought) = shell.terminal().what_is_sought() else {
            return;
        };
        let is_forward = sought.is_forward != is_turned;

        if self.is_awaiting_matches_of(&shell) {
            self.mark_search.awaited.push(is_forward);
            return;
        }

        let is_there = shell.terminal().go_to_a_match(is_forward);

        if !is_there {
            self.search_anew(shell, sought, is_forward);
        }
    }

    fn is_awaiting_matches_of(&self, shell: &Shell) -> bool {
        self.searching
            .as_ref()
            .is_some_and(|searching| searching.pane == shell.pane)
    }

    fn search_anew(&mut self, shell: Arc<Shell>, sought: Sought, is_forward: bool) {
        shell.terminal().seek_from_the_marker();

        let pane = shell.pane;
        let serial = self.searcher.ask(shell, sought.wanted, sought.options);

        self.searching = Some(Searching {
            pane,
            serial,
            steps: 0,
        });
        self.mark_search.awaited = vec![is_forward];
    }

    pub(super) fn lead_to_what_was_awaited(&mut self, shell: &Shell) {
        let awaited = mem::take(&mut self.mark_search.awaited);

        if awaited.is_empty() {
            return;
        }

        let mut terminal = shell.terminal();

        for is_forward in awaited {
            terminal.go_to_a_match(is_forward);
        }

        drop(terminal);
        self.stage.touched(shell.pane);
        self.is_stale = true;
    }
}

pub(super) fn is_for_marking(event: &KeyEvent) -> bool {
    marked_by(event).is_some()
        || event.modifiers.without_locks().bits() & !Modifiers::SHIFT.bits() == 0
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
        '/' => Some(Marked::Sought(true)),
        '?' => Some(Marked::Sought(false)),
        'n' => Some(Marked::SoughtAgain(false)),
        'N' => Some(Marked::SoughtAgain(true)),
        _ => None,
    }
}

pub(super) fn told_the_keys() -> Message {
    Message::new(KEYS, Instant::now())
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
    fn the_signs_that_search_are_those_that_are_typed_whatever_keys_type_them() {
        let typed = |letter, shifted| {
            marked_by(&KeyEvent {
                shifted: Some(shifted),
                ..KeyEvent::pressed(Key::Letter(letter), Modifiers::SHIFT)
            })
        };

        assert_eq!(
            with(Key::Letter('/'), Modifiers::NONE),
            Some(Marked::Sought(true))
        );
        assert_eq!(typed('/', '?'), Some(Marked::Sought(false)));
        assert_eq!(typed('7', '/'), Some(Marked::Sought(true)));
        assert_eq!(typed('ß', '?'), None);
        assert_eq!(
            with(Key::Letter('n'), Modifiers::NONE),
            Some(Marked::SoughtAgain(false))
        );
        assert_eq!(
            with(Key::Letter('n'), Modifiers::SHIFT),
            Some(Marked::SoughtAgain(true))
        );
        assert_eq!(with(Key::Letter('n'), Modifiers::CONTROL), None);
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
