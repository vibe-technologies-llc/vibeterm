use std::time::{Duration, Instant};

use super::Room;
use crate::{Entrance, Ink, Measure, Rect, Sketch, geometry::longest};

const LASTS: Duration = Duration::from_secs(6);
const BRIEF_ONE_LASTS: Duration = Duration::from_millis(700);
const MOST_LINES: usize = 10;
const FROM_THE_EDGE: f32 = 14.0;
const ASIDE: f32 = 13.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub text: String,
    pub until: Instant,
}

#[derive(Clone, Debug, PartialEq)]
struct Laid {
    card: Rect,
    lines: Vec<String>,
}

impl Message {
    pub fn new(text: &str, now: Instant) -> Self {
        Self {
            text: text.to_owned(),
            until: now + LASTS,
        }
    }

    pub fn brief(text: &str, now: Instant) -> Self {
        Self {
            until: now + BRIEF_ONE_LASTS,
            ..Self::new(text, now)
        }
    }

    pub fn card(&self, room: &Room, under: Option<Rect>, measure: &Measure) -> Rect {
        self.laid_out(room, under, measure).card
    }

    fn laid_out(&self, room: &Room, under: Option<Rect>, measure: &Measure) -> Laid {
        let margin = measure.of(FROM_THE_EDGE);
        let top = under.map_or(room.body.y, |under| under.bottom()) + margin;

        self.laid_at(room, measure, |width, _| {
            (room.body.right() - margin - width, top)
        })
    }

    pub fn draw(&self, room: &Room, under: Option<Rect>, on: &mut Sketch<'_>) {
        let laid = self.laid_out(room, under, on.measure);

        on.enter(Entrance::Message, (0.0, -8.0));
        laid.draw(on);
        on.entered();
    }

    pub fn draw_at_the_foot(&self, room: &Room, on: &mut Sketch<'_>) {
        let margin = on.of(FROM_THE_EDGE);

        let laid = self.laid_at(room, on.measure, |_, tall| {
            (room.body.x + margin, room.body.bottom() - margin - tall)
        });

        on.enter(Entrance::Address, (0.0, 8.0));
        laid.draw(on);
        on.entered();
    }

    fn laid_at(
        &self,
        room: &Room,
        measure: &Measure,
        corner: impl FnOnce(f32, f32) -> (f32, f32),
    ) -> Laid {
        let aside = measure.of(ASIDE);
        let widest = room.body.width - 2.0 * measure.of(FROM_THE_EDGE);

        let width_of = |text: &str| measure.width_of(text);
        let lines = wrapped(&self.text, widest - 2.0 * aside, MOST_LINES, width_of);
        let longest = lines
            .iter()
            .map(|line| measure.width_of(line))
            .fold(0.0, f32::max);

        let width = (longest + 2.0 * aside).ceil();
        let tall = height_of_a_line(measure) * lines.len() as f32 + measure.of(18.0);

        let (left, top) = corner(width, tall);

        Laid {
            card: Rect::new(left.round(), top.round(), width, tall),
            lines,
        }
    }
}

impl Laid {
    fn draw(&self, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let Self { card, lines } = self;

        let aside = on.of(ASIDE);
        let line = height_of_a_line(on.measure);
        let height = line * lines.len() as f32;

        on.card(*card, wear.raised, on.of(9.0));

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

fn height_of_a_line(measure: &Measure) -> f32 {
    measure.plain.height + measure.of(2.0)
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
