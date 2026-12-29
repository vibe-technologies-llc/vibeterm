use vibeterm_config::Design;
use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};

use super::{Room, draw_field};
use crate::{
    Entrance, Icon, Ink, Measure, Rect, Size, Sketch, TextField,
    chrome::{draw_island, island_of, leave_island},
};

const BESIDE: f32 = 360.0;
const PALETTE: f32 = 480.0;
const ISLAND: f32 = 430.0;
const BUTTON: f32 = 26.0;
const UNLESS_TYPED: &str = "Search the scrollback";
const HINTS: [(&str, &str, Searched); 3] = [
    ("↑", "older", Searched::Older),
    ("↓", "newer", Searched::Newer),
    ("esc", "leave", Searched::Left),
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

        match room.design {
            Design::Ledger => {
                on.fill(laid.card, wear.raised, 0.0);
                on.left(laid.icon, "/", Ink::of(wear.accent_ink, wear.raised).bold());
            }

            Design::Island => {
                draw_island(laid.card, on);
                on.enter(Entrance::Search, (0.0, 0.0));
            }

            Design::Rail => {
                on.enter(Entrance::Search, (0.0, -8.0));
                on.fill(laid.card, wear.raised, on.of(9.0));
            }

            _ => {
                on.enter(Entrance::Search, (0.0, -6.0));
                on.card(laid.card, wear.raised, on.of(9.0));
            }
        }

        if room.design != Design::Ledger {
            on.icon_within(laid.icon, 14.0, Icon::Search, wear.accent_ink, wear.raised);
        }

        draw_field(&self.field, laid.field, UNLESS_TYPED, true, wear.raised, on);
        on.right(laid.told, &self.told(), faint.small());

        for ((_, rect), (key, word, _)) in laid.parts.into_iter().zip(HINTS) {
            if room.design == Design::Ledger {
                let taken = on.left(
                    Rect {
                        x: rect.x + on.of(9.0),
                        ..rect
                    },
                    key,
                    Ink::of(wear.text, wear.raised),
                );
                let left = rect.x + on.of(14.0) + taken;

                on.left(
                    Rect {
                        x: left,
                        width: rect.right() - left,
                        ..rect
                    },
                    word,
                    faint,
                );
            } else {
                let icon = match word {
                    "older" => Icon::Up,
                    "newer" => Icon::Down,
                    _ => Icon::Close,
                };

                on.icon_within(rect, 13.0, icon, wear.text, wear.raised);
            }
        }

        if room.design != Design::Ledger {
            on.entered();
        }

        if room.design == Design::Island {
            leave_island(on);
        }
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
        let searched = HINTS.map(|(.., searched)| searched);

        let in_a_row = |card: Rect, aside: f32| {
            let icon = Rect::new(card.x + aside, card.y, measure.of(14.0), card.height);
            let right = card.right() - measure.of(5.0);
            let left = icon.right() + measure.of(8.0);
            let first = right - 3.0 * button;

            Laid {
                card,
                icon,
                field: Rect::new(left, card.y, (first - told - left).max(0.0), card.height),
                told: Rect::new(first - told, card.y, told - measure.of(4.0), card.height),
                parts: std::array::from_fn(|place| {
                    let left = first + button * place as f32;

                    (
                        searched[place],
                        Rect::new(left, card.y, button, card.height),
                    )
                }),
            }
        };

        match (room.design, room.gap) {
            (Design::Rail, Some(card)) => {
                let half = (card.height / 2.0).floor();
                let above = Rect {
                    height: half,
                    ..card
                };
                let below = Rect {
                    y: card.y + half,
                    height: half,
                    ..card
                };

                let row = in_a_row(below, measure.of(11.0));
                let icon = Rect {
                    y: above.y,
                    height: half,
                    ..row.icon
                };
                let left = icon.right() + measure.of(8.0);

                Laid {
                    card,
                    icon,
                    field: Rect::new(
                        left,
                        above.y,
                        (card.right() - measure.of(8.0) - left).max(0.0),
                        half,
                    ),
                    told: Rect {
                        x: icon.x,
                        width: row.parts[0].1.x - icon.x - measure.of(8.0),
                        ..below
                    },
                    parts: row.parts,
                }
            }

            (Design::Ledger, Some(card)) => {
                let mut right = card.right();
                let mut parts = [(Searched::Nothing, Rect::default()); 3];

                for (part, (key, word, searched)) in parts.iter_mut().zip(HINTS).rev() {
                    let width = measure.width_of(key) + measure.width_of(word) + measure.of(23.0);

                    right -= width;
                    *part = (searched, Rect::new(right, card.y, width, card.height));
                }

                let icon = Rect::new(
                    card.x + measure.of(9.0),
                    card.y,
                    measure.plain.width,
                    card.height,
                );
                let left = icon.right() + measure.of(9.0);

                Laid {
                    card,
                    icon,
                    field: Rect::new(left, card.y, (right - told - left).max(0.0), card.height),
                    told: Rect::new(right - told, card.y, told - measure.of(4.0), card.height),
                    parts,
                }
            }

            (Design::Hairline, _) => in_a_row(
                room.palette(PALETTE, measure.of(46.0), measure),
                measure.of(16.0),
            ),

            (Design::Island, _) => in_a_row(
                island_of(measure.of(ISLAND), measure.of(36.0), room.window, measure),
                measure.of(14.0),
            ),

            _ => {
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

                in_a_row(card, measure.of(12.0))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_config::Design;
    use vibeterm_core::{Key, KeyEvent, Modifiers};
    use vibeterm_theme::Catalog;

    use super::{Search, Searched};
    use crate::{
        Cover, Sketch, Tabs, Wear,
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
    fn in_every_design_a_search_has_its_steps_where_they_are_pressed_and_room_to_type() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let tabs = Tabs::with_one("one".to_owned());
        let measure = measure();
        let mut search = Search {
            found: 1204,
            ..Search::default()
        };

        search.field.insert("cache");

        for design in Design::ALL {
            let room = room(design, &tabs, Cover::Search);
            let laid = search.laid_out(&room, &measure);

            for (searched, rect) in laid.parts {
                let found = search.part_at(rect.x + 2.0, rect.y + 2.0, &room, &measure);

                assert_eq!(found, Some(searched), "{design:?}");
                assert_eq!(rect.shared_with(&WINDOW), rect, "{design:?}");
            }

            assert!(laid.field.width > 100.0, "{design:?}");
            assert_eq!(search.part_at(400.0, 300.0, &room, &measure), None);

            search.draw(&room, &mut Sketch::new(&wear, &measure));
        }
    }
}
