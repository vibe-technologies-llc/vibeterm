use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};

use super::{Entry, Picked};
use crate::{Entrance, Ink, Measure, Rect, Size, Sketch};

const ROW: f32 = 28.0;
const PARTING: f32 = 9.0;
const AROUND: f32 = 5.0;
const ASIDE: f32 = 9.0;
const ICON: f32 = 14.0;
const AFTER_THE_ICON: f32 = 10.0;
const BEFORE_THE_CHORD: f32 = 28.0;
const NARROWEST: f32 = 190.0;
const WIDEST: f32 = 420.0;
const FROM_THE_EDGE: f32 = 4.0;
const MOVES_AFTER: f32 = 6.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line<T> {
    Item(Entry<T>),
    Parting,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Menu<T> {
    lines: Vec<Line<T>>,
    at: (f32, f32),
    chosen: Option<usize>,
    scrolled: f32,
    is_let_go_of: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    card: Rect,
    list: Rect,
    most: f32,
}

impl<T> Line<T> {
    fn item(&self) -> Option<&Entry<T>> {
        match self {
            Self::Item(item) => Some(item),
            Self::Parting => None,
        }
    }

    fn height(&self, measure: &Measure) -> f32 {
        match self {
            Self::Item(_) => measure.of(ROW).max(measure.plain.height),
            Self::Parting => measure.of(PARTING),
        }
    }
}

impl<T: Clone> Menu<T> {
    pub fn of(groups: Vec<Vec<Entry<T>>>, at: (f32, f32)) -> Option<Self> {
        let mut lines = Vec::new();

        for group in groups.into_iter().filter(|group| !group.is_empty()) {
            if !lines.is_empty() {
                lines.push(Line::Parting);
            }

            lines.extend(group.into_iter().map(Line::Item));
        }

        (!lines.is_empty()).then_some(Self {
            lines,
            at,
            chosen: None,
            scrolled: 0.0,
            is_let_go_of: false,
        })
    }

    pub fn led_by_keys(self) -> Self {
        Self {
            chosen: Some(0),
            is_let_go_of: true,
            ..self
        }
    }

    pub(crate) fn picked(&self) -> Option<&Entry<T>> {
        self.lines.get(self.chosen?)?.item()
    }

    fn take(&self) -> Picked<T> {
        self.picked()
            .map_or(Picked::Nothing, |item| Picked::Taken(item.means.clone()))
    }

    pub fn typed(&mut self, event: &KeyEvent, window: Rect, measure: &Measure) -> Picked<T> {
        if event.stroke == Stroke::Release {
            return Picked::Nothing;
        }

        let count = self.lines.len();
        let last = count - 1;
        let is_plain = (event.modifiers.without_locks() & !Modifiers::SHIFT).is_empty();
        let is_back =
            event.key == Key::Up || event.key == Key::Tab && event.modifiers.has(Modifiers::SHIFT);

        match event.key {
            Key::Menu if event.stroke == Stroke::Repeat => return Picked::Nothing,
            Key::Escape | Key::Left | Key::Menu => return Picked::Left,
            Key::Enter | Key::Letter(' ') => return self.take(),
            _ if is_back => self.go_from(self.chosen.unwrap_or(0) + last, last),
            Key::Down | Key::Tab => self.go_from(self.chosen.map_or(0, |chosen| chosen + 1), 1),
            Key::Home | Key::PageUp => self.go_from(0, 1),
            Key::End | Key::PageDown => self.go_from(last, last),

            Key::Letter(letter) if is_plain => {
                let after = self.chosen.map_or(0, |chosen| chosen + 1);

                let found = (0..count).map(|step| (after + step) % count).find(|place| {
                    self.lines[*place]
                        .item()
                        .and_then(|item| item.text.chars().next())
                        .is_some_and(|first| first.to_lowercase().eq(letter.to_lowercase()))
                });

                self.chosen = found.or(self.chosen);
            }

            _ => return Picked::Nothing,
        }

        self.show_the_chosen(window, measure);
        Picked::Moved
    }

    fn go_from(&mut self, start: usize, step: usize) {
        let count = self.lines.len();

        self.chosen = (0..count)
            .map(|steps| (start + steps * step) % count)
            .find(|place| self.lines[*place].item().is_some());
    }

    fn show_the_chosen(&mut self, window: Rect, measure: &Measure) {
        let laid = self.laid_out(window, measure);

        let Some(chosen) = self.chosen else {
            return;
        };
        let top = self.top_of(chosen, measure);

        let bottom = top + self.lines[chosen].height(measure);

        self.scrolled = self
            .scrolled
            .clamp((bottom - laid.list.height).max(0.0), top)
            .min(laid.most);
    }

    fn top_of(&self, place: usize, measure: &Measure) -> f32 {
        self.lines[..place]
            .iter()
            .map(|line| line.height(measure))
            .sum()
    }

    pub fn scroll(&mut self, by: f32, (x, y): (f32, f32), window: Rect, measure: &Measure) {
        let most = self.laid_out(window, measure).most;

        self.scrolled = (self.scrolled + by).clamp(0.0, most);
        self.point(x, y, window, measure);
    }

    fn place_at(&self, x: f32, y: f32, window: Rect, measure: &Measure) -> Option<usize> {
        let laid = self.laid_out(window, measure);

        if !laid.list.holds(x, y) {
            return None;
        }

        let mut top = laid.list.y - self.scrolled.min(laid.most);

        self.lines.iter().position(|line| {
            let is_here = (top..top + line.height(measure)).contains(&y);

            top += line.height(measure);
            is_here && line.item().is_some()
        })
    }

    pub fn point(&mut self, x: f32, y: f32, window: Rect, measure: &Measure) -> bool {
        let chosen = self.place_at(x, y, window, measure);

        self.is_let_go_of |=
            (x - self.at.0).hypot(y - self.at.1) > measure.of(MOVES_AFTER) && chosen.is_some();

        let has_moved = chosen != self.chosen;

        self.chosen = chosen;
        has_moved
    }

    pub fn holds(&self, x: f32, y: f32, window: Rect, measure: &Measure) -> bool {
        self.laid_out(window, measure).card.holds(x, y)
    }

    pub fn pressed(&mut self, x: f32, y: f32, window: Rect, measure: &Measure) -> Picked<T> {
        if !self.holds(x, y, window, measure) {
            return Picked::Left;
        }

        self.chosen = self.place_at(x, y, window, measure);
        self.is_let_go_of = true;
        Picked::Nothing
    }

    pub fn released(&mut self, x: f32, y: f32, window: Rect, measure: &Measure) -> Picked<T> {
        let was_moved_to = self.is_let_go_of;

        self.is_let_go_of = true;

        if !was_moved_to || self.place_at(x, y, window, measure).is_none() {
            return Picked::Nothing;
        }

        self.chosen = self.place_at(x, y, window, measure);
        self.take()
    }

    fn laid_out(&self, window: Rect, measure: &Measure) -> Laid {
        let around = measure.of(AROUND);
        let edge = measure.of(FROM_THE_EDGE);
        let chord_of = |item: &Entry<T>| {
            item.chords.first().map_or(0.0, |chord| {
                measure.width_in(Size::Small, &in_words(chord)) + measure.of(BEFORE_THE_CHORD)
            })
        };

        let widest = self
            .lines
            .iter()
            .filter_map(Line::item)
            .map(|item| measure.width_of(&item.text) + chord_of(item))
            .fold(0.0, f32::max);
        let width = (widest + measure.of(2.0 * ASIDE + ICON + AFTER_THE_ICON) + 2.0 * around)
            .clamp(measure.of(NARROWEST), measure.of(WIDEST))
            .min(window.width - 2.0 * edge)
            .ceil();

        let whole = self.top_of(self.lines.len(), measure);
        let height = (whole + 2.0 * around)
            .min(window.height - 2.0 * edge)
            .max(1.0);

        let (x, y) = self.at;
        let left = if x + width + edge <= window.right() {
            x
        } else {
            x - width
        };
        let top = if y + height + edge <= window.bottom() {
            y
        } else {
            y - height
        };
        let within = |at: f32, start: f32, end: f32| at.min(end).max(start).round();

        let card = Rect::new(
            within(left, window.x + edge, window.right() - edge - width),
            within(top, window.y + edge, window.bottom() - edge - height),
            width,
            height,
        );
        let list = card.inset(around);

        Laid {
            card,
            list,
            most: (whole - list.height).max(0.0),
        }
    }

    pub fn draw(&self, window: Rect, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let laid = self.laid_out(window, on.measure);
        let scrolled = self.scrolled.min(laid.most).round();

        on.enter(Entrance::Menu, (0.0, -6.0));
        on.card(laid.card, wear.raised, on.of(9.0));

        let outer = on.clip_within(laid.list);
        let mut top = laid.list.y - scrolled;

        for (place, line) in self.lines.iter().enumerate() {
            let height = line.height(on.measure);
            let row = Rect {
                y: top,
                height,
                ..laid.list
            };

            top += height;

            match line {
                Line::Item(item) => {
                    let is_chosen = self.chosen == Some(place);

                    item.draw_in_a_menu(place, row, is_chosen, on);
                }

                Line::Parting => {
                    let line = row.centered(row.width - on.of(2.0 * ASIDE), on.thin());

                    on.fill(line, wear.line, 0.0);
                }
            }
        }

        on.clip_to(outer);
        on.scrolled("menu", laid.list, (scrolled, laid.most), true);
        on.entered();
    }
}

impl<T> Entry<T> {
    fn draw_in_a_menu(&self, place: usize, row: Rect, is_chosen: bool, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let behind = if is_chosen { wear.lifted } else { wear.raised };
        let aside = on.of(ASIDE);
        let icon = Rect::new(row.x + aside, row.y, on.of(ICON), row.height);
        let left = icon.right() + on.of(AFTER_THE_ICON);

        let within = Rect {
            x: left,
            width: (row.right() - aside - left).max(0.0),
            ..row
        };

        on.glow(("menu", place), row, behind, on.of(6.0), is_chosen);
        on.icon_within(
            icon,
            ICON,
            self.icon,
            if is_chosen {
                wear.accent_ink
            } else {
                wear.faint
            },
            behind,
        );

        let taken = self.chords.first().map_or(0.0, |chord| {
            on.right(
                within,
                &in_words(chord),
                Ink::of(wear.faint, behind).small(),
            ) + on.of(ASIDE)
        });

        on.left(
            Rect {
                width: (within.width - taken).max(0.0),
                ..within
            },
            &self.text,
            Ink::of(wear.text, behind),
        );
    }
}

fn in_words(chord: &str) -> String {
    let word = |key: &str| {
        let mut letters = key.chars();

        letters.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(letters).collect()
        })
    };

    chord
        .split('+')
        .map(word)
        .collect::<Vec<String>>()
        .join("+")
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};
    use vibeterm_theme::Catalog;

    use super::{Entry, Menu, Picked, in_words};
    use crate::{
        Icon, Rect, Shape, Sketch, Wear,
        overlay::tests::{WINDOW, measure},
    };

    fn item(text: &'static str) -> Entry<&'static str> {
        Entry {
            means: text,
            icon: Icon::Copy,
            text: text.to_owned(),
            about: String::new(),
            chords: vec!["ctrl+shift+c".to_owned()],
            marked: None,
        }
    }

    fn menu(at: (f32, f32)) -> Menu<&'static str> {
        Menu::of(
            vec![
                vec![item("Copy"), item("Paste")],
                Vec::new(),
                vec![item("Close")],
            ],
            at,
        )
        .unwrap()
    }

    #[test]
    fn a_menu_opened_in_a_strip_at_the_bottom_opens_upwards_within_the_window() {
        let measure = measure();
        let at = (40.0, WINDOW.bottom() - 10.0);

        let card = menu(at).laid_out(WINDOW, &measure).card;

        assert!(card.bottom() <= at.1);
        assert!(card.y >= WINDOW.y && card.bottom() <= WINDOW.bottom());
    }

    fn typed(menu: &mut Menu<&'static str>, key: Key) -> Picked<&'static str> {
        let event = KeyEvent::pressed(key, Modifiers::NONE);

        menu.typed(&event, WINDOW, &measure())
    }

    fn middle_of(menu: &Menu<&'static str>, place: usize, window: Rect) -> (f32, f32) {
        let measure = measure();
        let laid = menu.laid_out(window, &measure);
        let half = menu.lines[place].height(&measure) / 2.0;

        (
            laid.list.x + 20.0,
            laid.list.y + menu.top_of(place, &measure) + half - menu.scrolled,
        )
    }

    #[test]
    fn a_menu_stays_within_the_window_wherever_it_is_opened() {
        for window in [WINDOW, Rect::new(0.0, 0.0, 320.0, 80.0)] {
            for at in [(0.0, 0.0), (999.0, 599.0), (500.0, 300.0), (319.0, 79.0)] {
                let Rect {
                    x,
                    y,
                    width,
                    height,
                } = menu(at).laid_out(window, &measure()).card;

                assert!(x >= 0.0 && y >= 0.0, "{at:?}");
                assert!(x + width <= window.width, "{at:?}");
                assert!(y + height <= window.height, "{at:?}");
            }
        }
    }

    #[test]
    fn keys_go_round_past_what_parts_the_groups_and_letters_find_an_item() {
        let mut menu = menu((10.0, 10.0));

        assert_eq!(typed(&mut menu, Key::Enter), Picked::Nothing);

        for wanted in ["Copy", "Paste", "Close", "Copy"] {
            assert_eq!(typed(&mut menu, Key::Down), Picked::Moved);
            assert_eq!(menu.picked().unwrap().text, wanted);
        }

        for wanted in ["Close", "Paste"] {
            typed(&mut menu, Key::Up);

            assert_eq!(menu.picked().unwrap().text, wanted);
        }

        for wanted in ["Close", "Copy", "Close"] {
            typed(&mut menu, Key::Letter('c'));

            assert_eq!(menu.picked().unwrap().text, wanted);
        }

        let held = KeyEvent {
            stroke: Stroke::Repeat,
            ..KeyEvent::pressed(Key::Menu, Modifiers::NONE)
        };

        assert_eq!(typed(&mut menu, Key::Enter), Picked::Taken("Close"));
        assert_eq!(menu.typed(&held, WINDOW, &measure()), Picked::Nothing);
        assert_eq!(typed(&mut menu, Key::Menu), Picked::Left);
        assert_eq!(typed(&mut menu, Key::Escape), Picked::Left);
    }

    #[test]
    fn the_press_that_opened_it_takes_nothing_unless_it_was_dragged_to_an_item() {
        let measure = measure();
        let mut clicked = menu((100.0, 100.0));

        assert_eq!(
            clicked.released(102.0, 108.0, WINDOW, &measure),
            Picked::Nothing
        );

        let (x, y) = middle_of(&clicked, 1, WINDOW);

        assert_eq!(clicked.pressed(x, y, WINDOW, &measure), Picked::Nothing);
        assert_eq!(
            clicked.released(x, y, WINDOW, &measure),
            Picked::Taken("Paste")
        );
        assert_eq!(clicked.pressed(900.0, 5.0, WINDOW, &measure), Picked::Left);

        let mut dragged = menu((100.0, 100.0));

        let (x, y) = middle_of(&dragged, 3, WINDOW);

        assert!(dragged.point(x, y, WINDOW, &measure));
        assert_eq!(
            dragged.released(x, y, WINDOW, &measure),
            Picked::Taken("Close")
        );
    }

    #[test]
    fn a_menu_longer_than_the_window_is_scrolled_to_what_is_chosen() {
        let window = Rect::new(0.0, 0.0, 320.0, 80.0);
        let measure = measure();
        let mut menu = menu((10.0, 10.0));

        menu.typed(
            &KeyEvent::pressed(Key::End, Modifiers::NONE),
            window,
            &measure,
        );

        let (x, y) = middle_of(&menu, 3, window);

        assert!(menu.scrolled > 0.0);
        assert_eq!(menu.place_at(x, y, window, &measure), Some(3));
    }

    #[test]
    fn everything_in_it_is_drawn_with_its_chord_beside_it() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();

        let mut sketch = Sketch::new(&wear, &measure);

        menu((10.0, 10.0)).draw(WINDOW, &mut sketch);

        let written: Vec<&str> = sketch
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();

        for text in ["Copy", "Paste", "Close"] {
            assert!(written.contains(&text), "{written:?}");
        }

        assert_eq!(in_words("ctrl+page-up"), "Ctrl+Page-up");
        assert!(written.contains(&"Ctrl+Shift+C"));
    }

    #[test]
    fn nothing_to_do_is_no_menu() {
        assert!(Menu::<()>::of(vec![Vec::new()], (0.0, 0.0)).is_none());
    }
}
