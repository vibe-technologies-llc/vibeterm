use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};

use super::{Room, draw_choice};
use crate::{Entrance, Ink, Measure, Rect, Size, Sketch};

const NO: &str = "Keep";
const WIDTH: f32 = 300.0;
const PADDING: f32 = 14.0;
const BUTTON: f32 = 28.0;
const BESIDE: f32 = 13.0;
const MOST_LINES: usize = 6;
const WIDEST_LINES: f32 = 560.0;
const LEFT_OUT: &str = "…";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question<T> {
    pub asked: String,
    pub about: String,
    pub yes: String,
    pub means: T,
    pub(crate) no: String,
    pub(crate) lines: Vec<String>,
    says_yes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    card: Rect,
    asked: Rect,
    about: Rect,
    lines: Rect,
    shown: usize,
    yes: Rect,
    no: Rect,
}

impl<T> Question<T> {
    pub fn new(asked: String, about: String, yes: &str, means: T) -> Self {
        Self {
            asked,
            about,
            yes: yes.to_owned(),
            means,
            no: NO.to_owned(),
            lines: Vec::new(),
            says_yes: true,
        }
    }

    pub fn or(self, no: &str) -> Self {
        Self {
            no: no.to_owned(),
            ..self
        }
    }

    pub fn showing(self, lines: impl Iterator<Item = String>) -> Self {
        let mut shown: Vec<String> = lines.take(MOST_LINES + 1).collect();

        if shown.len() > MOST_LINES {
            shown.truncate(MOST_LINES - 1);
            shown.push("… and more that is not shown".to_owned());
        }

        Self {
            lines: shown,
            ..self
        }
    }

    pub fn unless_sure(self) -> Self {
        Self {
            says_yes: false,
            ..self
        }
    }

    pub(crate) const fn is_about_to_say_yes(&self) -> bool {
        self.says_yes
    }

    pub fn typed(&mut self, event: &KeyEvent) -> Option<Answer> {
        let held = event.modifiers.without_locks();

        if event.stroke == Stroke::Release || !(held & !Modifiers::SHIFT).is_empty() {
            return None;
        }

        match event.key {
            Key::Escape | Key::Letter('n') => Some(Answer::No),
            Key::Letter('y') => Some(Answer::Yes),
            Key::Enter | Key::Letter(' ') if self.says_yes => Some(Answer::Yes),
            Key::Enter | Key::Letter(' ') => Some(Answer::No),

            Key::Tab | Key::Left | Key::Right => {
                self.says_yes = !self.says_yes;
                None
            }

            _ => None,
        }
    }

    pub fn answer_at(&self, x: f32, y: f32, room: &Room, measure: &Measure) -> Option<Answer> {
        let laid = self.laid_out(room, measure);

        if laid.yes.holds(x, y) {
            Some(Answer::Yes)
        } else if laid.no.holds(x, y) || !laid.card.holds(x, y) {
            Some(Answer::No)
        } else {
            None
        }
    }

    pub fn draw(&self, room: &Room, on: &mut Sketch<'_>) {
        let laid = self.laid_out(room, on.measure);
        let wear = *on.wear;

        let radius = on.of(7.0);

        on.enter(Entrance::Question, (0.0, -6.0));

        room.draw_the_hook(laid.card, wear.warning, on);

        on.card(laid.card, wear.raised, on.of(10.0));
        on.left(laid.asked, &self.asked, Ink::of(wear.text, wear.raised));
        on.left(
            laid.about,
            &self.about,
            Ink::of(wear.faint, wear.raised).small(),
        );
        self.draw_the_lines(laid.lines, laid.shown, on);
        draw_choice(laid.yes, &self.yes, true, self.says_yes, radius, on);
        draw_choice(laid.no, &self.no, false, !self.says_yes, radius, on);
        on.entered();
    }

    fn lines_shown(&self, most: usize) -> Vec<&str> {
        let all = self.lines.iter().map(String::as_str);

        if most >= self.lines.len() {
            return all.collect();
        }

        let marked = (most >= 2).then_some(LEFT_OUT);
        let last = self.lines.last().map(String::as_str).filter(|_| most > 0);

        all.take(most.saturating_sub(2))
            .chain(marked)
            .chain(last)
            .collect()
    }

    fn draw_the_lines(&self, rect: Rect, shown: usize, on: &mut Sketch<'_>) {
        if self.lines.is_empty() {
            return;
        }

        let wear = *on.wear;
        let tall = on.measure.code.height;
        let inner = Rect {
            x: rect.x + on.of(9.0),
            y: rect.y + on.of(6.0),
            width: rect.width - 2.0 * on.of(9.0),
            height: tall,
        };

        on.fill(rect, wear.ground, on.of(6.0));

        for (place, line) in self.lines_shown(shown).into_iter().enumerate() {
            on.left(
                inner.moved(0.0, tall * place as f32),
                line,
                Ink::of(wear.text, wear.ground).sized(Size::Code),
            );
        }
    }

    fn laid_out(&self, room: &Room, measure: &Measure) -> Laid {
        let padding = measure.of(PADDING);
        let line = measure.plain.height + measure.of(3.0);
        let button = |text: &str| measure.width_of(text) + 2.0 * measure.of(BESIDE);
        let tall = measure.of(BUTTON).max(measure.plain.height + 4.0);
        let gap = measure.of(8.0);
        let yes = button(&self.yes);
        let no = button(&self.no);
        let widest = self
            .lines
            .iter()
            .map(|line| measure.width_in(Size::Code, line) + 2.0 * measure.of(9.0))
            .fold(0.0, f32::max)
            .min(measure.of(WIDEST_LINES));

        let without_lines = 2.0 * line + tall + 2.5 * padding;
        let around_the_lines = 2.0 * measure.of(6.0) + padding * 0.5;

        let fitting = (room.window.height - without_lines - around_the_lines) / measure.code.height;
        let shown = self.lines.len().min((fitting.max(0.0) as usize).max(1));
        let lines = if shown == 0 {
            0.0
        } else {
            shown as f32 * measure.code.height + 2.0 * measure.of(6.0)
        };

        let width = measure
            .of(WIDTH)
            .max(measure.width_in(Size::Small, &self.about) + 2.0 * padding)
            .max(widest + 2.0 * padding)
            .min(room.window.width - 2.0 * gap)
            .round();
        let below = if lines > 0.0 {
            lines + padding * 0.5
        } else {
            0.0
        };
        let height = without_lines + below;
        let middle = room
            .from
            .map_or(room.window.width / 2.0, |from| from.x + from.width / 2.0);

        let left = (middle - measure.of(60.0))
            .min(room.window.width - gap - width)
            .max(gap)
            .round();
        let top = room
            .hung(height.round(), measure.of(5.0))
            .min(room.window.height - height.round())
            .max(0.0);

        let card = Rect::new(left, top, width, height.round());
        let inner = card.x + padding;
        let first = card.y + padding;
        let across = width - 2.0 * padding;

        let told = (first + 2.0 * line + padding * 0.5).round();
        let buttons = (told + below).round();

        Laid {
            card,
            asked: Rect::new(inner, first, across, line),
            about: Rect::new(inner, first + line, across, line),
            lines: Rect::new(inner, told, across, lines),
            shown,
            yes: Rect::new(inner, buttons, yes, tall),
            no: Rect::new(inner + yes + (tall / 4.0).round(), buttons, no, tall),
        }
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Key, KeyEvent, Modifiers};
    use vibeterm_theme::Catalog;

    use super::{Answer, Question};
    use crate::{
        Pane, Rect, Room, Shape, Sketch, Tab, Tabs, Wear,
        overlay::tests::{WINDOW, measure, room, room_below},
    };

    fn press(key: Key) -> KeyEvent {
        KeyEvent::pressed(key, Modifiers::NONE)
    }

    #[test]
    fn a_question_about_a_tab_of_a_strip_at_the_bottom_stands_above_it() {
        let measure = measure();
        let tabs = Tabs::with_one("one".to_owned());
        let question = Question::new(
            "Close?".to_owned(),
            "cargo is still running.".to_owned(),
            "Close",
            (),
        );

        for has_a_strip in [true, false] {
            let room = room_below(&tabs, Some(tabs.focused().id), has_a_strip);
            let laid = question.laid_out(&room, &measure);
            let floor = if has_a_strip {
                room.chrome.y
            } else {
                WINDOW.bottom()
            };

            assert!(laid.card.bottom() < floor, "{has_a_strip}");
            assert!(laid.card.bottom() > floor - 12.0, "{has_a_strip}");
            assert!(laid.card.y >= WINDOW.y, "{has_a_strip}");
        }
    }

    #[test]
    fn a_question_is_answered_by_key_and_by_pointer() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();

        let mut tabs = Tabs::with_one("one".to_owned());

        tabs.open_beside_the_focused(Tab::of(Pane::new("two".to_owned())));

        for about in [None, Some(tabs.focused().id)] {
            let room = room(&tabs, about);
            let mut question = Question::new(
                "Close?".to_owned(),
                "cargo is still running.".to_owned(),
                "Close",
                (),
            );

            let laid = question.laid_out(&room, &measure);
            let answer = |x: f32, y: f32| question.answer_at(x + 1.0, y + 1.0, &room, &measure);

            assert_eq!(answer(laid.yes.x, laid.yes.y), Some(Answer::Yes));
            assert_eq!(answer(laid.no.x, laid.no.y), Some(Answer::No));
            assert_eq!(answer(laid.asked.x, laid.asked.y), None);
            assert_eq!(laid.yes.shared_with(&WINDOW), laid.yes);
            assert_eq!(laid.no.shared_with(&WINDOW), laid.no);
            assert!(laid.asked.width >= measure.width_of("Close?"));

            question.draw(&room, &mut Sketch::new(&wear, &measure));

            assert_eq!(question.typed(&press(Key::Tab)), None);
            assert_eq!(question.typed(&press(Key::Enter)), Some(Answer::No));
            assert_eq!(question.typed(&press(Key::Tab)), None);
            assert_eq!(question.typed(&press(Key::Enter)), Some(Answer::Yes));
            assert_eq!(question.typed(&press(Key::Escape)), Some(Answer::No));
        }
    }

    #[test]
    fn what_a_question_shows_is_cut_and_fits_and_one_that_is_unsure_says_no() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let tabs = Tabs::with_one("one".to_owned());
        let room = room(&tabs, None);

        let mut question = Question::new("Paste?".to_owned(), String::new(), "Paste", ())
            .or("Cancel")
            .showing((0..40).map(|line| format!("{line} {}", "long ".repeat(90))))
            .unless_sure();

        let laid = question.laid_out(&room, &measure);

        question.draw(&room, &mut Sketch::new(&wear, &measure));

        assert_eq!(question.lines.len(), 6);
        assert_eq!(question.lines[5], "… and more that is not shown");
        assert_eq!(laid.card.shared_with(&WINDOW), laid.card);
        assert!(laid.lines.bottom() < laid.yes.y && laid.yes.bottom() < laid.card.bottom());
        assert_eq!(question.typed(&press(Key::Enter)), Some(Answer::No));
    }

    #[test]
    fn a_question_with_six_lines_stays_within_a_window_of_the_least_height() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let tabs = Tabs::with_one("one".to_owned());
        let roomy = room(&tabs, None);
        let low = Room {
            window: Rect {
                height: 160.0,
                ..roomy.window
            },
            body: Rect {
                height: 160.0 - roomy.body.y,
                ..roomy.body
            },
            ..roomy
        };
        let question = Question::new("Paste?".to_owned(), "Six lines".to_owned(), "Paste", ())
            .showing((1..=6).map(|line| format!("line {line}")));

        let laid = question.laid_out(&low, &measure);
        let mut sketch = Sketch::new(&wear, &measure);

        question.draw(&low, &mut sketch);

        let written: Vec<&str> = sketch
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { text, .. } if text.starts_with("line") || text == "…" => {
                    Some(&**text)
                }

                _ => None,
            })
            .collect();

        assert_eq!(laid.card.shared_with(&low.window), laid.card);
        assert!(laid.lines.bottom() < laid.yes.y && laid.yes.bottom() <= laid.card.bottom());
        assert_eq!(written, ["…", "line 6"]);
    }

    #[test]
    fn a_question_ignores_keys_held_with_control_alt_or_super_and_keeps_shift_and_locks() {
        let mut question = Question::new("Paste?".to_owned(), String::new(), "Paste", ());

        for held in [
            Modifiers::CONTROL,
            Modifiers::ALT,
            Modifiers::SUPER,
            Modifiers::CONTROL | Modifiers::SHIFT,
        ] {
            for key in [
                Key::Letter('y'),
                Key::Letter('n'),
                Key::Letter(' '),
                Key::Enter,
                Key::Escape,
                Key::Tab,
                Key::Left,
                Key::Right,
            ] {
                assert_eq!(question.typed(&KeyEvent::pressed(key, held)), None);
                assert!(question.is_about_to_say_yes());
            }
        }

        assert_eq!(
            question.typed(&KeyEvent::pressed(Key::Tab, Modifiers::SHIFT)),
            None
        );
        assert!(!question.is_about_to_say_yes());
        assert_eq!(
            question.typed(&KeyEvent::pressed(
                Key::Letter('y'),
                Modifiers::CAPS_LOCK | Modifiers::NUM_LOCK,
            )),
            Some(Answer::Yes)
        );
        assert_eq!(
            question.typed(&KeyEvent::pressed(Key::Letter('n'), Modifiers::CAPS_LOCK)),
            Some(Answer::No)
        );
    }
}
