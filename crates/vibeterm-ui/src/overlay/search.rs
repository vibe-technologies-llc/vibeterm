use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};

use super::{Room, draw_field};
use crate::{Entrance, Icon, Ink, Measure, Rect, Size, Sketch, TextField};

const BESIDE: f32 = 440.0;
const BUTTON: f32 = 26.0;
const SWITCH_GAP: f32 = 3.0;
const GROUP_GAP: f32 = 6.0;
const UNLESS_TYPED: &str = "Search the scrollback";
const SWITCHES: [(&str, Searched); 3] = [
    ("Aa", Searched::ToggleCase),
    ("W", Searched::ToggleWords),
    (".*", Searched::ToggleRegex),
];
const STEPS: [(Icon, Searched); 3] = [
    (Icon::Up, Searched::Older),
    (Icon::Down, Searched::Newer),
    (Icon::Close, Searched::Left),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Search {
    pub field: TextField,
    pub found: usize,
    pub shown: usize,
    pub minds_case: bool,
    pub whole_words: bool,
    pub is_regex: bool,
    pub is_invalid: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Searched {
    Changed,
    Older,
    Newer,
    Left,
    ToggleCase,
    ToggleWords,
    ToggleRegex,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    card: Rect,
    icon: Rect,
    field: Rect,
    told: Rect,
    parts: [(Searched, Rect); 6],
}

impl Search {
    pub fn typed(&mut self, event: &KeyEvent) -> Searched {
        if event.stroke == Stroke::Release {
            return Searched::Nothing;
        }

        let shift = event.modifiers.has(Modifiers::SHIFT);
        let alt_only = event.modifiers.has(Modifiers::ALT)
            && !event.modifiers.has(Modifiers::CONTROL)
            && !event.modifiers.has(Modifiers::SUPER);

        match event.key {
            Key::Escape => Searched::Left,
            Key::Enter | Key::Function(3) if shift => Searched::Newer,
            Key::Enter | Key::Function(3) | Key::Up => Searched::Older,
            Key::Down => Searched::Newer,

            Key::Letter('c' | 'C') if alt_only => {
                self.minds_case = !self.minds_case;
                Searched::Changed
            }

            Key::Letter('w' | 'W') if alt_only => {
                self.whole_words = !self.whole_words;
                Searched::Changed
            }

            Key::Letter('r' | 'R') if alt_only => {
                self.is_regex = !self.is_regex;
                Searched::Changed
            }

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

    pub fn card(&self, room: &Room, measure: &Measure) -> Rect {
        self.laid_out(room, measure).card
    }

    pub fn part_at(&self, x: f32, y: f32, room: &Room, measure: &Measure) -> Option<Searched> {
        let laid = self.laid_out(room, measure);

        if !laid.card.holds(x, y) {
            return None;
        }

        laid.parts
            .into_iter()
            .find(|(_, rect)| rect.holds(x, y))
            .map(|(searched, _)| searched)
            .or(Some(Searched::Nothing))
    }

    pub fn draw(&self, room: &Room, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let laid = self.laid_out(room, on.measure);
        let told_ink = if self.is_invalid {
            Ink::of(wear.danger, wear.raised).small()
        } else {
            Ink::of(wear.faint, wear.raised).small()
        };
        let states = [self.minds_case, self.whole_words, self.is_regex];
        let radius = on.of(6.0);
        let pad = on.of(6.0);

        on.enter(Entrance::Search, (0.0, -6.0));
        on.card(laid.card, wear.raised, on.of(9.0));
        on.icon_within(laid.icon, 14.0, Icon::Search, wear.accent_ink, wear.raised);
        draw_field(&self.field, laid.field, UNLESS_TYPED, true, wear.raised, on);

        if laid.told.width > 0.0 {
            on.right(laid.told, &self.told(), told_ink);
        }

        for (((_, rect), (label, _)), is_on) in laid.parts[..3].iter().zip(SWITCHES).zip(states) {
            let pill = Rect::new(
                rect.x,
                rect.y + pad,
                rect.width,
                (rect.height - 2.0 * pad).max(0.0),
            );

            if is_on {
                on.fill(pill, wear.accent, radius);
                on.middle(
                    pill,
                    label,
                    Ink::of(wear.on_accent, wear.accent).small().bold(),
                );
            } else {
                on.border(pill, wear.line, radius, on.thin());
                on.middle(pill, label, Ink::of(wear.faint, wear.raised).small());
            }
        }

        for ((_, rect), (icon, _)) in laid.parts[3..].iter().zip(STEPS) {
            on.icon_within(*rect, 13.0, icon, wear.text, wear.raised);
        }

        on.entered();
    }

    fn told(&self) -> String {
        if self.field.text.is_empty() {
            String::new()
        } else if self.is_invalid {
            "not a pattern".to_owned()
        } else if self.found == 0 {
            "none".to_owned()
        } else {
            format!("{} of {}", self.shown + 1, self.found)
        }
    }

    fn laid_out(&self, room: &Room, measure: &Measure) -> Laid {
        let button = measure.of(BUTTON);
        let switch_gap = measure.of(SWITCH_GAP);
        let group_gap = measure.of(GROUP_GAP);
        let told_text = self.told();
        let told_raw = if told_text.is_empty() {
            0.0
        } else {
            measure.width_in(Size::Small, &told_text) + measure.of(8.0)
        };
        let aside = measure.of(14.0);
        let width = measure
            .of(BESIDE)
            .min(room.body.width - 2.0 * aside)
            .max(0.0);

        let card = Rect::new(
            room.body.right() - aside - width,
            room.body.y + measure.of(10.0),
            width,
            measure.of(38.0),
        );
        let icon = Rect::new(
            card.x + measure.of(12.0),
            card.y,
            measure.of(14.0),
            card.height,
        );
        let left = icon.right() + measure.of(8.0);
        let steps_first = card.right() - measure.of(5.0) - 3.0 * button;
        let switches_width = 3.0 * button + 2.0 * switch_gap;

        let switches_first = steps_first - group_gap - switches_width;
        let available = (switches_first - left).max(0.0);
        let told_width = told_raw.min(available);

        let field_width = (available - told_width).max(0.0);

        Laid {
            card,
            icon,
            field: Rect::new(left, card.y, field_width, card.height),
            told: Rect::new(
                left + field_width,
                card.y,
                (told_width - measure.of(4.0)).max(0.0),
                card.height,
            ),
            parts: std::array::from_fn(|place| {
                if place < 3 {
                    let x = switches_first + (button + switch_gap) * place as f32;

                    (SWITCHES[place].1, Rect::new(x, card.y, button, card.height))
                } else {
                    let step = place - 3;
                    let x = steps_first + button * step as f32;

                    (STEPS[step].1, Rect::new(x, card.y, button, card.height))
                }
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Key, KeyEvent, Modifiers};
    use vibeterm_theme::Catalog;

    use super::{Search, Searched};
    use crate::{
        Shape, Sketch, Tabs, Wear,
        overlay::tests::{WINDOW, measure, room},
    };

    fn press(key: Key) -> KeyEvent {
        KeyEvent::pressed(key, Modifiers::NONE)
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
    }

    #[test]
    fn the_field_that_searches_takes_the_keys_by_grapheme() {
        let mut search = Search::default();

        search.field.insert("ae\u{301}");

        assert_eq!(search.typed(&press(Key::Backspace)), Searched::Changed);
        assert_eq!(search.field.text, "a");
    }

    #[test]
    fn a_search_has_its_steps_where_they_are_pressed_and_room_to_type() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let tabs = Tabs::with_one("one".to_owned());
        let measure = measure();
        let mut search = Search {
            found: 1204,
            ..Search::default()
        };

        search.field.insert("cache");

        let room = room(&tabs, None);
        let laid = search.laid_out(&room, &measure);

        for (searched, rect) in laid.parts {
            let found = search.part_at(rect.x + 2.0, rect.y + 2.0, &room, &measure);

            assert_eq!(found, Some(searched));
            assert_eq!(rect.shared_with(&WINDOW), rect);
        }

        assert!(laid.field.width > 100.0);
        assert_eq!(search.part_at(400.0, 300.0, &room, &measure), None);

        let drawn = |composing: &'static str| {
            let mut sketch = Sketch {
                composing,
                ..Sketch::new(&wear, &measure)
            };

            search.draw(&room, &mut sketch);
            sketch
        };
        let says = |sketch: &Sketch<'_>, wanted: &str| {
            sketch
                .shapes
                .iter()
                .any(|shape| matches!(shape, Shape::Text { text, .. } if text == wanted))
        };

        let resting = drawn("");
        let composing = drawn("ni hao");

        assert!(says(&resting, "cache") && says(&composing, "cacheni hao"));
        assert!(
            laid.field
                .holds(composing.typed_at.unwrap().x, composing.typed_at.unwrap().y)
        );
        assert_eq!(composing.typed_at, resting.typed_at);
    }

    #[test]
    fn each_switch_toggles_by_its_key_and_button_and_reports_an_invalid_pattern() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let tabs = Tabs::with_one("one".to_owned());
        let measure = measure();
        let room = room(&tabs, None);
        let mut search = Search::default();

        for (letter, check) in [
            ('c', (true, false, false)),
            ('w', (true, true, false)),
            ('r', (true, true, true)),
        ] {
            let key = KeyEvent::pressed(Key::Letter(letter), Modifiers::ALT);

            assert_eq!(search.typed(&key), Searched::Changed);
            assert_eq!(
                (search.minds_case, search.whole_words, search.is_regex),
                check
            );
            assert!(search.field.text.is_empty());
        }

        let laid = search.laid_out(&room, &measure);
        let switch_hits: Vec<Option<Searched>> = laid
            .parts
            .into_iter()
            .map(|(_, rect)| search.part_at(rect.x + 2.0, rect.y + 2.0, &room, &measure))
            .collect();

        assert!(switch_hits.contains(&Some(Searched::ToggleCase)));
        assert!(switch_hits.contains(&Some(Searched::ToggleWords)));
        assert!(switch_hits.contains(&Some(Searched::ToggleRegex)));

        search.field.insert("[");
        search.is_invalid = true;

        let mut sketch = Sketch::new(&wear, &measure);

        search.draw(&room, &mut sketch);

        assert!(
            sketch
                .shapes
                .iter()
                .any(|shape| matches!(shape, Shape::Text { text, .. } if text == "not a pattern"))
        );
    }
}
