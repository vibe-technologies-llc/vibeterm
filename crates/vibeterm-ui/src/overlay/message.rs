use std::time::{Duration, Instant};

use vibeterm_config::Design;

use super::Room;
use crate::{
    Entrance, Ink, Rect, Size, Sketch,
    chrome::{draw_island, island_of, leave_island},
    geometry::longest,
};

const LASTS: Duration = Duration::from_secs(6);
const BRIEF_ONE_LASTS: Duration = Duration::from_millis(700);
const MOST_LINES: usize = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub text: String,
    pub until: Instant,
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

    pub fn draw(&self, room: &Room, on: &mut Sketch<'_>) {
        let wear = *on.wear;

        if let (Design::Ledger, Some(line)) = (room.design, room.gap) {
            let aside = on.of(9.0);
            let inner = Rect {
                x: line.x + aside,
                width: line.width - 2.0 * aside,
                ..line
            };

            on.enter(Entrance::Message, (0.0, 6.0));
            on.fill(line, wear.raised, 0.0);

            let taken = on.left(inner, "!", Ink::of(wear.accent_ink, wear.raised).bold()) + aside;
            let text = self.text.lines().collect::<Vec<&str>>().join("  ");

            on.left(
                Rect {
                    x: inner.x + taken,
                    width: inner.width - taken,
                    ..inner
                },
                &text,
                Ink::of(wear.text, wear.raised),
            );
            on.entered();
            return;
        }

        let aside = on.of(13.0);
        let size = if matches!(room.design, Design::Rail | Design::Hairline) {
            Size::Small
        } else {
            Size::Plain
        };
        let widest = match (room.design, room.gap) {
            (Design::Rail, Some(gap)) => gap.width,
            (Design::Hairline, _) => room.window.width * 0.6,
            (Design::Island, _) => room.window.width - on.of(48.0),
            _ => room.body.width - on.of(28.0),
        };

        let line = on.measure.letters(size).height + on.of(2.0);
        let width_of = |text: &str| on.measure.width_in(size, text);
        let lines = wrapped(&self.text, widest - 2.0 * aside, MOST_LINES, width_of);
        let longest = lines
            .iter()
            .map(|line| on.measure.width_in(size, line))
            .fold(0.0, f32::max);
        let width = (longest + 2.0 * aside).ceil();

        let height = line * lines.len() as f32;

        let card = match (room.design, room.gap) {
            (Design::Rail, Some(gap)) => {
                let height = (height + on.of(20.0)).min(gap.height);
                let card = Rect {
                    y: gap.bottom() - height,
                    height,
                    ..gap
                };

                on.enter(Entrance::Message, (0.0, 8.0));
                on.fill(card, wear.raised, on.of(9.0));
                card
            }

            (Design::Hairline, _) => {
                let is_right = room
                    .from
                    .is_some_and(|from| from.x < room.window.width / 2.0);
                let left = if is_right {
                    room.window.width - on.of(10.0) - width
                } else {
                    on.of(10.0)
                };
                let card = Rect::new(left.round(), room.body.y, width, height + on.of(8.0));
                let radius = on.of(7.0);

                on.enter(Entrance::Message, (0.0, -12.0));
                on.fill(card, wear.lifted, radius);
                on.fill(
                    Rect {
                        height: radius,
                        ..card
                    },
                    wear.lifted,
                    0.0,
                );
                card
            }

            (Design::Island, _) => {
                let height = (height + on.of(12.0)).max(on.of(30.0));
                let card = island_of(width + on.of(10.0), height, room.window, on.measure);

                draw_island(card, on);
                on.enter(Entrance::Message, (0.0, 0.0));
                card
            }

            _ => {
                let aside = on.of(14.0);
                let height = height + on.of(18.0);

                let card = Rect::new(
                    room.body.x + aside,
                    (room.body.bottom() - aside - height).round(),
                    width,
                    height,
                );

                on.enter(Entrance::Message, (0.0, 8.0));
                on.card(card, wear.raised, on.of(9.0));
                card
            }
        };

        let behind = if room.design == Design::Hairline {
            wear.lifted
        } else {
            wear.raised
        };
        let top = card.y + ((card.height - height) / 2.0).round();

        for (place, text) in lines.iter().enumerate() {
            let row = Rect::new(
                card.x + aside,
                top + line * place as f32,
                card.width - aside,
                line,
            );

            if room.design == Design::Island {
                on.middle(
                    Rect {
                        x: card.x,
                        width: card.width,
                        ..row
                    },
                    text,
                    Ink::of(wear.text, behind).sized(size),
                );
            } else {
                on.left(row, text, Ink::of(wear.text, behind).sized(size));
            }
        }

        on.entered();

        if room.design == Design::Island {
            leave_island(on);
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

    use vibeterm_config::Design;
    use vibeterm_theme::Catalog;

    use super::{Message, wrapped};
    use crate::{
        Cover, Shape, Sketch, Tabs, Wear, columns,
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
    fn in_every_design_a_message_is_written_within_the_window() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let tabs = Tabs::with_one("one".to_owned());

        let message = Message::new(
            "The font Iosevka is not installed. Hack is used.\nAnother line.",
            Instant::now(),
        );

        for design in Design::ALL {
            let room = room(design, &tabs, Cover::Message);
            let mut sketch = Sketch::new(&wear, &measure);

            message.draw(&room, &mut sketch);

            let mut written = String::new();

            for shape in &sketch.shapes {
                if let Shape::Text {
                    x, y, text, size, ..
                } = shape
                {
                    let width = measure.width_in(*size, text);

                    assert!(*x >= 0.0 && x + width <= WINDOW.width, "{design:?} {text}");
                    assert!(*y >= 0.0 && *y < WINDOW.height, "{design:?} {text}");

                    written.push_str(text);
                    written.push(' ');
                }
            }

            assert!(written.contains("Iosevka"), "{design:?}");
            assert!(written.contains("Another"), "{design:?}");
        }
    }
}
