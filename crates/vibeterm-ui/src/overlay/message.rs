use std::time::{Duration, Instant};

use super::Room;
use crate::{Entrance, Ink, Moving, Rect, Sketch, Tint, geometry::longest};

const LASTS: Duration = Duration::from_secs(6);
const BRIEF_ONE_LASTS: Duration = Duration::from_millis(700);
const MOST_LINES: usize = 10;
const FROM_THE_EDGE: f32 = 14.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub text: String,
    pub until: Instant,
    pub drains_from: Option<Instant>,
}

impl Message {
    pub fn new(text: &str, now: Instant) -> Self {
        Self {
            text: text.to_owned(),
            until: now + LASTS,
            drains_from: None,
        }
    }

    pub fn brief(text: &str, now: Instant) -> Self {
        Self {
            until: now + BRIEF_ONE_LASTS,
            ..Self::new(text, now)
        }
    }

    pub fn draw(&self, room: &Room, under: Option<Rect>, on: &mut Sketch<'_>) {
        let margin = on.of(FROM_THE_EDGE);
        let top = under.map_or(room.body.y, |under| under.bottom()) + margin;

        on.enter(Entrance::Message, (0.0, -8.0));
        self.draw_at(room, on, |width, _| {
            (room.body.right() - margin - width, top)
        });
        on.entered();
    }

    pub fn draw_at_the_foot(&self, room: &Room, on: &mut Sketch<'_>) {
        let margin = on.of(FROM_THE_EDGE);

        on.enter(Entrance::Address, (0.0, 8.0));
        self.draw_at(room, on, |_, tall| {
            (room.body.x + margin, room.body.bottom() - margin - tall)
        });
        on.entered();
    }

    fn draw_at(
        &self,
        room: &Room,
        on: &mut Sketch<'_>,
        corner: impl FnOnce(f32, f32) -> (f32, f32),
    ) {
        let wear = *on.wear;

        let aside = on.of(13.0);
        let widest = room.body.width - 2.0 * on.of(FROM_THE_EDGE);

        let line = on.measure.plain.height + on.of(2.0);
        let width_of = |text: &str| on.measure.width_of(text);
        let lines = wrapped(&self.text, widest - 2.0 * aside, MOST_LINES, width_of);
        let longest = lines
            .iter()
            .map(|line| on.measure.width_of(line))
            .fold(0.0, f32::max);
        let width = (longest + 2.0 * aside).ceil();

        let height = line * lines.len() as f32;

        let tall = height + on.of(18.0);

        let (left, top) = corner(width, tall);

        let card = Rect::new(left.round(), top.round(), width, tall);

        on.card(card, wear.raised, on.of(9.0));

        if let Some(from) = self.drains_from {
            let aside = on.of(9.0);
            let line = Rect {
                x: card.x + aside,
                y: card.bottom() - on.of(4.0),
                width: card.width - 2.0 * aside,
                height: on.of(2.0).max(1.0),
            };

            on.moving(Moving::Drain {
                rect: line,
                tint: Tint::solid(wear.accent),
                from,
                until: self.until,
            });
        }

        let top = card.y + ((card.height - height) / 2.0).round();

        for (place, text) in lines.iter().enumerate() {
            let row = Rect::new(
                card.x + aside,
                top + line * place as f32,
                card.width - aside,
                line,
            );

            on.left(row, text, Ink::of(wear.text, wear.raised));
        }
    }
}

fn wrapped(text: &str, across: f32, most: usize, width_of: impl Fn(&str) -> f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();

    for line in text.lines() {
        let mut row = String::new();

        for word in line.split_whitespace() {
            let mut word = word;

            if !row.is_empty() && width_of(&format!("{row} {word}")) > across {
                lines.push(std::mem::take(&mut row));
            }

            while width_of(word) > across {
                let end = longest(word, |end| width_of(&word[..end]) <= across)
                    .unwrap_or(0)
                    .max(word.chars().next().map_or(0, char::len_utf8));

                lines.push(word[..end].to_owned());
                word = &word[end..];
            }

            if word.is_empty() {
                continue;
            }

            if !row.is_empty() {
                row.push(' ');
            }

            row.push_str(word);
        }

        lines.push(row);
    }

    lines.truncate(most);
    lines
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use vibeterm_theme::Catalog;

    use super::{Message, wrapped};
    use crate::{
        Rect, Shape, Sketch, Tabs, Wear, columns,
        overlay::tests::{WINDOW, measure, room},
    };

    fn cells(text: &str) -> f32 {
        text.chars().map(columns).sum::<usize>() as f32
    }

    #[test]
    fn a_text_is_broken_between_words_and_a_word_too_long_wherever_it_must() {
        assert_eq!(
            wrapped("the font is not installed", 11.0, 9, cells),
            ["the font is", "not", "installed"]
        );
        assert_eq!(
            wrapped("/a/very/long/path x", 8.0, 9, cells),
            ["/a/very/", "long/pat", "h x"]
        );
        assert_eq!(wrapped("漢字漢字", 5.0, 9, cells), ["漢字", "漢字"]);
        assert_eq!(wrapped("a b c", 1.0, 2, cells), ["a", "b"]);
    }

    #[test]
    fn a_message_is_written_within_the_window() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let tabs = Tabs::with_one("one".to_owned());

        let message = Message::new(
            "The font Iosevka is not installed. Hack is used.\nAnother line.",
            Instant::now(),
        );

        let room = room(&tabs, None);
        let mut sketch = Sketch::new(&wear, &measure);

        message.draw(&room, None, &mut sketch);

        let mut written = String::new();

        for shape in &sketch.shapes {
            if let Shape::Text {
                x, y, text, size, ..
            } = shape
            {
                let width = measure.width_in(*size, text);

                assert!(*x >= 0.0 && x + width <= WINDOW.width, "{text}");
                assert!(*y >= 0.0 && *y < WINDOW.height, "{text}");

                written.push_str(text);
                written.push(' ');
            }
        }

        assert!(written.contains("Iosevka"));
        assert!(written.contains("Another"));

        let card_of = |under: Option<Rect>| {
            let mut sketch = Sketch::new(&wear, &measure);

            message.draw(&room, under, &mut sketch);
            sketch
                .shapes
                .iter()
                .find_map(|shape| match shape {
                    Shape::Border { rect, .. } => Some(*rect),
                    _ => None,
                })
                .unwrap()
        };
        let card = card_of(None);
        let search = Rect::new(500.0, 40.0, 200.0, 40.0);

        assert!(card.right() > room.body.right() - 20.0 && card.y < room.body.y + 20.0);
        assert!(card_of(Some(search)).y > search.bottom());
    }
}
