use std::time::{Duration, Instant};

use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};

use crate::{Icon, Measure, Rect, Sketch, TextField};

const QUESTION_WIDTH: f32 = 420.0;
const SEARCH_WIDTH: f32 = 360.0;
const ROW: f32 = 34.0;
const PADDING: f32 = 18.0;
const MESSAGE_LASTS: Duration = Duration::from_secs(6);
const LINES_OF_A_MESSAGE: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question<T> {
    pub asked: String,
    pub about: String,
    pub yes: String,
    pub means: T,
    says_yes: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
}

impl<T> Question<T> {
    pub fn new(asked: String, about: String, yes: &str, means: T) -> Self {
        Self {
            asked,
            about,
            yes: yes.to_owned(),
            means,
            says_yes: true,
        }
    }

    pub fn typed(&mut self, event: &KeyEvent) -> Option<Answer> {
        if event.stroke == Stroke::Release {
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

    pub fn answer_at(&self, x: f32, y: f32, within: Rect, measure: &Measure) -> Option<Answer> {
        let (card, no, yes) = self.laid_out(within, measure);

        if yes.holds(x, y) {
            Some(Answer::Yes)
        } else if no.holds(x, y) || !card.holds(x, y) {
            Some(Answer::No)
        } else {
            None
        }
    }

    pub fn draw(&self, within: Rect, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let (card, no, yes) = self.laid_out(within, on.measure);
        let padding = on.of(PADDING);
        let width = card.width - 2.0 * padding;
        let letter = on.measure.letter_height;
        let radius = on.of(8.0);

        on.faded(within, wear.ground, 0.55, 0.0);
        on.card(card, wear.raised, on.of(12.0));
        on.heading(
            card.x + padding,
            card.y + padding,
            &on.measure.fitted(&self.asked, width),
            wear.text,
            wear.raised,
        );
        on.text(
            card.x + padding,
            card.y + padding + letter * 1.5,
            &on.measure.fitted(&self.about, width),
            wear.faint,
            wear.raised,
        );

        on.fill(no, wear.lifted, radius);
        on.text_centered(no, "Cancel", wear.text, wear.lifted);
        on.fill(yes, wear.accent, radius);
        on.text_centered(yes, &self.yes, wear.on_accent, wear.accent);

        let chosen = if self.says_yes { yes } else { no };

        on.border(
            chosen.inset(-on.of(3.0)),
            wear.accent,
            radius + on.of(3.0),
            on.of(2.0).max(1.0),
        );
    }

    fn laid_out(&self, within: Rect, measure: &Measure) -> (Rect, Rect, Rect) {
        let padding = measure.of(PADDING);
        let row = measure.of(ROW);
        let height = 3.0 * padding + 2.5 * measure.letter_height + row;
        let widest = within.width - 2.0 * padding;
        let card = within.centered(
            measure.of(QUESTION_WIDTH).min(widest).round(),
            height.round(),
        );
        let button = |text: &str| measure.width_of(text) + 2.0 * padding;
        let top = card.bottom() - padding - row;
        let yes_width = button(&self.yes);
        let no_width = button("Cancel");
        let yes = Rect::new(card.right() - padding - yes_width, top, yes_width, row);
        let no = Rect::new(yes.x - measure.of(12.0) - no_width, top, no_width, row);

        (card, no, yes)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    pub field: TextField,
    pub found: usize,
    pub shown: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Searched {
    Changed,
    Older,
    Newer,
    Left,
    Nothing,
}

impl Search {
    pub fn typed(&mut self, event: &KeyEvent) -> Searched {
        if event.stroke == Stroke::Release {
            return Searched::Nothing;
        }

        let shift = event.modifiers.has(Modifiers::SHIFT);

        match event.key {
            Key::Escape => Searched::Left,
            Key::Enter | Key::Function(3) if shift => Searched::Newer,
            Key::Enter | Key::Function(3) | Key::Up => Searched::Older,
            Key::Down => Searched::Newer,

            _ => {
                let before = self.field.text.clone();

                self.field.typed(event);

                if self.field.text == before {
                    Searched::Nothing
                } else {
                    Searched::Changed
                }
            }
        }
    }

    pub fn part_at(&self, x: f32, y: f32, within: Rect, measure: &Measure) -> Option<Searched> {
        let (card, older, newer, close) = Self::laid_out(within, measure);

        if !card.holds(x, y) {
            return None;
        }

        [
            (older, Searched::Older),
            (newer, Searched::Newer),
            (close, Searched::Left),
        ]
        .into_iter()
        .find(|(rect, _)| rect.holds(x, y))
        .map(|(_, searched)| searched)
        .or(Some(Searched::Nothing))
    }

    pub fn draw(&self, within: Rect, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let (card, older, newer, close) = Self::laid_out(within, on.measure);
        let icon = on.of(14.0);
        let left = card.x + on.of(12.0);

        on.card(card, wear.raised, on.of(10.0));
        on.icon(
            Rect::new(left, card.y, icon, card.height).centered(icon, icon),
            Icon::Search,
            wear.faint,
            wear.raised,
        );

        let told = match (self.field.text.is_empty(), self.found) {
            (true, _) => String::new(),
            (false, 0) => "none".to_owned(),
            (false, found) => format!("{}/{found}", self.shown + 1),
        };
        let told_width = on.measure.width_of(&told);
        let field_left = left + icon + on.of(8.0);
        let field = Rect::new(
            field_left,
            card.y,
            (older.x - field_left - told_width - on.of(12.0)).max(0.0),
            card.height,
        );

        draw_field(&self.field, field, "Search", true, wear.raised, on);
        on.text_within(
            Rect::new(
                older.x - told_width - on.of(6.0),
                card.y,
                told_width + 1.0,
                card.height,
            ),
            &told,
            wear.faint,
            wear.raised,
        );

        for (rect, shape) in [(older, Icon::Up), (newer, Icon::Down), (close, Icon::Close)] {
            on.icon(rect.centered(icon, icon), shape, wear.text, wear.raised);
        }
    }

    fn laid_out(within: Rect, measure: &Measure) -> (Rect, Rect, Rect, Rect) {
        let aside = measure.of(12.0);
        let height = measure.of(ROW + 6.0).max(measure.letter_height * 1.5);
        let width = measure
            .of(SEARCH_WIDTH)
            .min(within.width - 2.0 * aside)
            .max(0.0);
        let card = Rect::new(
            within.right() - aside - width,
            within.y + aside,
            width,
            height,
        );
        let button = measure.of(26.0);
        let at = |from_right: f32| {
            Rect::new(
                card.right() - measure.of(6.0) - button * from_right,
                card.y,
                button,
                height,
            )
        };

        (card, at(3.0), at(2.0), at(1.0))
    }
}

pub fn draw_field(
    field: &TextField,
    rect: Rect,
    unless_typed: &str,
    is_focused: bool,
    behind: vibeterm_core::Rgb,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let letter = on.measure.letter_height;
    let y = (rect.y + (rect.height - letter) / 2.0).round();

    if field.text.is_empty() {
        on.text_within(rect, unless_typed, wear.faint, behind);
    }

    let before = on.measure.width_of(field.before_the_cursor());
    let caret = on.of(2.0).max(1.0);
    let scrolled = (before + caret - rect.width).max(0.0);

    on.clip_to(Some(rect));
    on.text(rect.x - scrolled, y, &field.text, wear.text, behind);

    if is_focused {
        on.fill(
            Rect::new((rect.x + before - scrolled).round(), y, caret, letter),
            wear.accent,
            0.0,
        );
    }

    on.clip_to(None);
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub lines: Vec<String>,
    pub until: Instant,
}

impl Message {
    pub fn new(text: &str, now: Instant) -> Self {
        Self {
            lines: text
                .lines()
                .take(LINES_OF_A_MESSAGE)
                .map(str::to_owned)
                .collect(),
            until: now + MESSAGE_LASTS,
        }
    }

    pub fn draw(&self, within: Rect, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let padding = on.of(14.0);
        let letter = on.measure.letter_height;
        let widest = within.width - 4.0 * padding;
        let lines: Vec<String> = self
            .lines
            .iter()
            .map(|line| on.measure.fitted(line, widest))
            .collect();
        let width = lines
            .iter()
            .map(|line| on.measure.width_of(line))
            .fold(0.0, f32::max)
            + 2.0 * padding;
        let height = letter * lines.len() as f32 + 1.4 * padding;
        let card = Rect::new(
            (within.x + (within.width - width) / 2.0).round(),
            (within.bottom() - height - padding).round(),
            width.round(),
            height.round(),
        );

        on.card(card, wear.raised, on.of(10.0));

        for (place, line) in lines.iter().enumerate() {
            on.text(
                card.x + padding,
                card.y + 0.7 * padding + letter * place as f32,
                line,
                wear.text,
                wear.raised,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Key, KeyEvent, Modifiers};

    use super::{Answer, Question, Search, Searched};
    use crate::{Measure, Rect};

    const MEASURE: Measure = Measure {
        scale: 1.0,
        letter_width: 8.0,
        letter_height: 18.0,
    };
    const WINDOW: Rect = Rect::new(0.0, 40.0, 800.0, 500.0);

    fn press(key: Key) -> KeyEvent {
        KeyEvent::pressed(key, Modifiers::NONE)
    }

    #[test]
    fn a_question_is_answered_by_key_and_by_pointer() {
        let mut question = Question::new("Close?".to_owned(), String::new(), "Close", ());
        let (card, no, yes) = question.laid_out(WINDOW, &MEASURE);

        assert_eq!(
            question.answer_at(yes.x + 1.0, yes.y + 1.0, WINDOW, &MEASURE),
            Some(Answer::Yes)
        );
        assert_eq!(
            question.answer_at(no.x + 1.0, no.y + 1.0, WINDOW, &MEASURE),
            Some(Answer::No)
        );
        assert_eq!(
            question.answer_at(card.x + 1.0, card.y + 1.0, WINDOW, &MEASURE),
            None
        );
        assert_eq!(question.typed(&press(Key::Tab)), None);
        assert_eq!(question.typed(&press(Key::Enter)), Some(Answer::No));
        assert_eq!(question.typed(&press(Key::Tab)), None);
        assert_eq!(question.typed(&press(Key::Enter)), Some(Answer::Yes));
        assert_eq!(question.typed(&press(Key::Escape)), Some(Answer::No));
    }

    #[test]
    fn a_search_tells_a_change_from_a_step() {
        let mut search = Search::default();
        let letter = KeyEvent {
            text: "a".to_owned(),
            ..press(Key::Letter('a'))
        };

        assert_eq!(search.typed(&letter), Searched::Changed);
        assert_eq!(search.typed(&press(Key::Left)), Searched::Nothing);
        assert_eq!(search.typed(&press(Key::Enter)), Searched::Older);
        assert_eq!(
            search.typed(&KeyEvent::pressed(Key::Enter, Modifiers::SHIFT)),
            Searched::Newer
        );
        assert_eq!(search.typed(&press(Key::Escape)), Searched::Left);
        assert_eq!(search.part_at(0.0, 0.0, WINDOW, &MEASURE), None);
    }
}
