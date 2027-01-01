use vibeterm_core::{Key, KeyEvent, Stroke};

use super::{Room, draw_field};
use crate::{Aloud, Entrance, Ink, Kind, Measure, Rect, Sketch, TabId, TextField};

const WIDTH: f32 = 300.0;
const PADDING: f32 = 12.0;
const FIELD: f32 = 32.0;
const INSET: f32 = 8.0;
const UNLESS_TYPED: &str = "Default title";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rename {
    pub tab: TabId,
    pub field: TextField,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Renamed {
    Kept(String),
    Left,
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    card: Rect,
    heading: Rect,
    box_rect: Rect,
    field: Rect,
}

impl Rename {
    pub fn of(tab: TabId, current: &str) -> Self {
        let mut field = TextField::with(current);

        field.select_all();

        Self { tab, field }
    }

    pub fn typed(&mut self, event: &KeyEvent) -> Renamed {
        if event.stroke == Stroke::Release {
            return Renamed::Nothing;
        }

        match event.key {
            Key::Escape => Renamed::Left,
            Key::Enter => Renamed::Kept(self.field.text.clone()),

            _ => {
                self.field.typed(event);
                Renamed::Nothing
            }
        }
    }

    pub fn holds(&self, x: f32, y: f32, room: &Room, measure: &Measure) -> bool {
        self.laid_out(room, measure).card.holds(x, y)
    }

    pub fn field_holds(&self, x: f32, y: f32, room: &Room, measure: &Measure) -> bool {
        self.laid_out(room, measure).box_rect.holds(x, y)
    }

    pub fn aloud(&self) -> Aloud {
        Aloud::of(Kind::Entry, "Tab", "Name the tab").holding(self.field.text.as_str())
    }

    pub fn draw(&self, room: &Room, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let laid = self.laid_out(room, on.measure);

        on.enter(Entrance::Rename, (0.0, -6.0));

        room.draw_the_hook(laid.card, wear.accent, on);

        on.card(laid.card, wear.raised, on.of(10.0));
        on.left(
            laid.heading,
            "Name the tab",
            Ink::of(wear.faint, wear.raised).small(),
        );
        on.fill(laid.box_rect, wear.ground, on.of(6.0));
        on.border(laid.box_rect, wear.accent, on.of(6.0), on.thin());
        draw_field(&self.field, laid.field, UNLESS_TYPED, true, wear.ground, on);
        on.entered();
    }

    fn laid_out(&self, room: &Room, measure: &Measure) -> Laid {
        let padding = measure.of(PADDING);
        let gap = measure.of(8.0);
        let heading_height = measure.small.height + measure.of(2.0);
        let field_height = measure
            .of(FIELD)
            .max(measure.plain.height + measure.of(10.0));
        let between = measure.of(6.0);
        let width = measure.of(WIDTH).min(room.window.width - 2.0 * gap).round();

        let height = (2.0 * padding + heading_height + between + field_height).round();
        let middle = room
            .from
            .map_or(room.window.width / 2.0, |from| from.x + from.width / 2.0);
        let left = (middle - width / 2.0)
            .min(room.window.width - gap - width)
            .max(gap)
            .round();

        let card = Rect::new(left, room.hung(height, measure.of(6.0)), width, height);
        let inner = card.x + padding;
        let across = (width - 2.0 * padding).max(0.0);

        let heading = Rect::new(inner, card.y + padding, across, heading_height);
        let box_rect = Rect::new(inner, heading.bottom() + between, across, field_height);
        let inset = measure.of(INSET);

        let field = Rect::new(
            box_rect.x + inset,
            box_rect.y,
            (box_rect.width - 2.0 * inset).max(0.0),
            box_rect.height,
        );

        Laid {
            card,
            heading,
            box_rect,
            field,
        }
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Key, KeyEvent, Modifiers};
    use vibeterm_theme::Catalog;

    use super::{Rename, Renamed};
    use crate::{
        Kind, Shape, Sketch, TabId, Tabs, Wear,
        overlay::tests::{WINDOW, measure, room, room_below},
    };

    fn press(key: Key) -> KeyEvent {
        KeyEvent::pressed(key, Modifiers::NONE)
    }

    #[test]
    fn what_hangs_from_a_strip_at_the_bottom_stands_above_it_or_above_the_edge() {
        let measure = measure();
        let tabs = Tabs::with_one("one".to_owned());
        let tab = tabs.focused().id;
        let rename = Rename::of(tab, "current");

        let with = rename.laid_out(&room_below(&tabs, Some(tab), true), &measure);
        let without = rename.laid_out(&room_below(&tabs, Some(tab), false), &measure);
        let strip = room_below(&tabs, Some(tab), true).chrome;

        assert!(with.card.bottom() < strip.y);
        assert!(with.card.bottom() > strip.y - 12.0);
        assert!(without.card.bottom() < WINDOW.bottom());
        assert!(without.card.bottom() > WINDOW.bottom() - 12.0);
    }

    #[test]
    fn renaming_starts_selected_keeps_on_enter_cancels_on_escape_and_clears_when_empty() {
        let mut rename = Rename::of(TabId::another(), "current");

        assert_eq!(rename.field.selected(), Some(0..7));

        let letter = KeyEvent {
            text: "a".to_owned(),
            ..press(Key::Letter('a'))
        };

        assert_eq!(rename.typed(&letter), Renamed::Nothing);
        assert_eq!(rename.field.text, "a");
        assert_eq!(
            rename.typed(&press(Key::Enter)),
            Renamed::Kept("a".to_owned())
        );
        assert_eq!(rename.typed(&press(Key::Escape)), Renamed::Left);
        assert_eq!(rename.typed(&press(Key::Backspace)), Renamed::Nothing);
        assert_eq!(
            rename.typed(&press(Key::Enter)),
            Renamed::Kept(String::new())
        );
    }

    #[test]
    fn the_field_that_renames_takes_the_keys_by_grapheme() {
        let mut rename = Rename::of(TabId::another(), "ae\u{301}");

        rename.typed(&press(Key::Right));
        rename.typed(&press(Key::Backspace));

        assert_eq!(rename.field.text, "a");
    }

    #[test]
    fn renaming_draws_composing_text_and_speaks_aloud() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let tabs = Tabs::with_one("one".to_owned());
        let measure = measure();
        let tab = tabs.focused().id;

        let room = room(&tabs, Some(tab));
        let mut rename = Rename::of(tab, "work");

        rename.typed(&press(Key::Right));

        let laid = rename.laid_out(&room, &measure);
        let aloud = rename.aloud();

        assert_eq!(laid.card.shared_with(&WINDOW), laid.card);
        assert!(rename.holds(laid.card.x + 2.0, laid.card.y + 2.0, &room, &measure));
        assert!(!rename.holds(900.0, 500.0, &room, &measure));
        assert_eq!(aloud.kind, Kind::Entry);
        assert_eq!(aloud.name, "Name the tab");
        assert_eq!(aloud.text, "work");

        let drawn = |composing: &'static str| {
            let mut sketch = Sketch {
                composing,
                ..Sketch::new(&wear, &measure)
            };

            rename.draw(&room, &mut sketch);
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

        assert!(says(&resting, "work") && says(&composing, "workni hao"));
        assert!(
            laid.field
                .holds(composing.typed_at.unwrap().x, composing.typed_at.unwrap().y)
        );
        assert_eq!(composing.typed_at, resting.typed_at);
    }
}
