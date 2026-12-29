use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};

use super::{Room, draw_field};
use crate::{Entrance, Icon, Ink, Measure, Rect, Size, Sketch, TextField};

const BESIDE: f32 = 360.0;
const BUTTON: f32 = 26.0;
const UNLESS_TYPED: &str = "Search the scrollback";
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Searched {
    Changed,
    Older,
    Newer,
    Left,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    card: Rect,
    icon: Rect,
    field: Rect,
    told: Rect,
    parts: [(Searched, Rect); 3],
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
        let faint = Ink::of(wear.faint, wear.raised);

        on.enter(Entrance::Search, (0.0, -6.0));
        on.card(laid.card, wear.raised, on.of(9.0));
        on.icon_within(laid.icon, 14.0, Icon::Search, wear.accent_ink, wear.raised);
        draw_field(&self.field, laid.field, UNLESS_TYPED, true, wear.raised, on);
        on.right(laid.told, &self.told(), faint.small());

        for ((_, rect), (icon, _)) in laid.parts.into_iter().zip(STEPS) {
            on.icon_within(rect, 13.0, icon, wear.text, wear.raised);
        }

        on.entered();
    }

    fn told(&self) -> String {
        match (self.field.text.is_empty(), self.found) {
            (true, _) => String::new(),
            (false, 0) => "none".to_owned(),
            (false, found) => format!("{} of {found}", self.shown + 1),
        }
    }

    fn laid_out(&self, room: &Room, measure: &Measure) -> Laid {
        let button = measure.of(BUTTON);
        let told = measure.width_in(Size::Small, &self.told()) + measure.of(8.0);
        let aside = measure.of(16.0);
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
        let first = card.right() - measure.of(5.0) - 3.0 * button;

        Laid {
            card,
            icon,
            field: Rect::new(left, card.y, (first - told - left).max(0.0), card.height),
            told: Rect::new(first - told, card.y, told - measure.of(4.0), card.height),
            parts: std::array::from_fn(|place| {
                let left = first + button * place as f32;

                (STEPS[place].1, Rect::new(left, card.y, button, card.height))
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
}
