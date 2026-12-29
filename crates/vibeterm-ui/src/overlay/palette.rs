use vibeterm_config::Design;
use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};

use super::{Room, draw_field};
use crate::{
    Along, Entrance, Glider, Icon, Ink, Measure, Rect, Sketch, TextField,
    chrome::{draw_island, island_of, leave_island},
    keycaps::{draw_chords, width_of_chords},
};

const WIDTH: f32 = 560.0;
const HEAD: f32 = 46.0;
const ROW: f32 = 32.0;
const FOOT: f32 = 6.0;
const ASIDE: f32 = 16.0;
const MOST_ROWS: usize = 9;
const UNLESS_TYPED: &str = "Type what to do, a tab, a setting or a theme";
const NOTHING: &str = "Nothing is called that";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry<T> {
    pub means: T,
    pub icon: Icon,
    pub text: String,
    pub about: String,
    pub chords: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked<T> {
    Taken(T),
    Left,
    Moved,
    Nothing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Palette<T> {
    pub field: TextField,
    entries: Vec<Entry<T>>,
    shown: Vec<usize>,
    chosen: usize,
    first: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    card: Rect,
    field: Rect,
    icon: Rect,
    list: Rect,
    row: f32,
}

impl<T: Clone> Palette<T> {
    pub fn of(entries: Vec<Entry<T>>) -> Self {
        Self {
            field: TextField::default(),
            shown: (0..entries.len()).collect(),
            entries,
            chosen: 0,
            first: 0,
        }
    }

    pub fn chosen(&self) -> Option<&T> {
        self.shown
            .get(self.chosen)
            .map(|place| &self.entries[*place].means)
    }

    pub fn typed(&mut self, event: &KeyEvent) -> Picked<T> {
        if event.stroke == Stroke::Release {
            return Picked::Nothing;
        }

        let is_control = event.modifiers.without_locks() == Modifiers::CONTROL;
        let last = self.shown.len().saturating_sub(1);

        match event.key {
            Key::Escape => return Picked::Left,

            Key::Enter => {
                return self
                    .chosen()
                    .cloned()
                    .map_or(Picked::Nothing, Picked::Taken);
            }

            Key::Up => self.step(self.chosen.checked_sub(1).unwrap_or(last)),
            Key::Letter('p') if is_control => self.step(self.chosen.checked_sub(1).unwrap_or(last)),
            Key::Down | Key::Tab => self.step(if self.chosen == last {
                0
            } else {
                self.chosen + 1
            }),
            Key::Letter('n') if is_control => self.step((self.chosen + 1).min(last)),
            Key::PageUp => self.step(self.chosen.saturating_sub(MOST_ROWS)),
            Key::PageDown => self.step((self.chosen + MOST_ROWS).min(last)),

            _ => {
                let before = self.field.text.clone();

                self.field.typed(event);

                if self.field.text != before {
                    self.seek();
                }
            }
        }

        Picked::Moved
    }

    pub fn insert(&mut self, text: &str) {
        self.field.insert(text);
        self.seek();
    }

    fn seek(&mut self) {
        let words = self.field.text.to_lowercase();
        let mut found: Vec<(usize, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(place, entry)| Some((entry.distance_from(&words)?, place)))
            .collect();

        found.sort_by_key(|(distance, _)| *distance);
        self.shown = found.into_iter().map(|(_, place)| place).collect();
        self.chosen = 0;
        self.first = 0;
    }

    fn step(&mut self, to: usize) {
        self.chosen = to;
        self.first = self.first.clamp((to + 1).saturating_sub(MOST_ROWS), to);
    }

    pub fn scroll(&mut self, down: i32) {
        let most = self.shown.len().saturating_sub(MOST_ROWS);

        self.first = self.first.saturating_add_signed(down as isize).min(most);
    }

    pub fn holds(&self, x: f32, y: f32, room: &Room, measure: &Measure) -> bool {
        self.laid_out(room, measure).card.holds(x, y)
    }

    fn row_at(&self, x: f32, y: f32, room: &Room, measure: &Measure) -> Option<usize> {
        let laid = self.laid_out(room, measure);
        let row = self.first + ((y - laid.list.y) / laid.row) as usize;

        (laid.list.holds(x, y) && row < self.shown.len()).then_some(row)
    }

    pub fn point(&mut self, x: f32, y: f32, room: &Room, measure: &Measure) -> bool {
        match self.row_at(x, y, room, measure) {
            Some(row) if row != self.chosen => {
                self.chosen = row;
                true
            }

            _ => false,
        }
    }

    pub fn pressed(&mut self, x: f32, y: f32, room: &Room, measure: &Measure) -> Picked<T> {
        if !self.holds(x, y, room, measure) {
            return Picked::Left;
        }

        match self.row_at(x, y, room, measure) {
            Some(row) => {
                self.chosen = row;
                self.chosen()
                    .cloned()
                    .map_or(Picked::Nothing, Picked::Taken)
            }

            None => Picked::Nothing,
        }
    }

    fn laid_out(&self, room: &Room, measure: &Measure) -> Laid {
        let head = measure.of(HEAD);
        let row = measure.of(ROW).max(measure.plain.height);
        let foot = measure.of(FOOT);

        let most = (((room.window.height - head) / row) as usize)
            .saturating_sub(3)
            .max(1);

        let rows = self.shown.len().clamp(1, MOST_ROWS).min(most) as f32;
        let height = head + rows * row + foot;

        let card = match (room.design, room.gap) {
            (Design::Island, _) => island_of(measure.of(WIDTH), height, room.window, measure),

            (Design::Ledger, Some(line)) => {
                let width = measure.of(WIDTH).min(room.window.width);

                Rect::new(line.x, (line.y - height).max(0.0), width, height)
            }

            _ => room.palette(WIDTH, height, measure),
        };
        let aside = measure.of(ASIDE);

        let icon = Rect::new(card.x + aside, card.y, measure.of(14.0), head);
        let left = icon.right() + measure.of(9.0);

        Laid {
            card,
            icon,
            field: Rect::new(left, card.y, (card.right() - aside - left).max(0.0), head),
            list: Rect::new(card.x, card.y + head, card.width, rows * row),
            row,
        }
    }

    pub fn draw(&self, room: &Room, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let laid = self.laid_out(room, on.measure);
        let radius = match room.design {
            Design::Ledger => 0.0,
            _ => on.of(10.0),
        };

        match room.design {
            Design::Island => {
                draw_island(laid.card, on);
                on.enter(Entrance::Palette, (0.0, 0.0));
            }

            Design::Ledger => {
                on.enter(Entrance::Palette, (0.0, 8.0));
                on.card(laid.card, wear.raised, 0.0);
            }

            _ => {
                on.enter(Entrance::Palette, (0.0, -8.0));
                on.card(laid.card, wear.raised, radius);
            }
        }

        on.icon_within(laid.icon, 14.0, Icon::Search, wear.accent_ink, wear.raised);
        draw_field(&self.field, laid.field, UNLESS_TYPED, true, wear.raised, on);
        on.fill(
            Rect {
                y: laid.list.y - on.thin(),
                height: on.thin(),
                ..laid.list
            },
            wear.line,
            0.0,
        );

        if self.shown.is_empty() {
            on.left(
                Rect {
                    x: laid.icon.x,
                    width: laid.list.width - on.of(2.0 * ASIDE),
                    ..laid.list
                },
                NOTHING,
                Ink::of(wear.faint, wear.raised),
            );
        }

        let rows = (laid.list.height / laid.row).round() as usize;
        let within = |row: usize| {
            Rect::new(
                laid.list.x,
                laid.list.y + laid.row * (row - self.first) as f32,
                laid.list.width,
                laid.row,
            )
        };
        let is_in_sight = (self.first..self.first + rows).contains(&self.chosen);

        if is_in_sight && !self.shown.is_empty() {
            let row = within(self.chosen).inset(on.of(3.0));

            on.gliding(
                Glider::Picked,
                Along::Down,
                row,
                wear.lifted,
                radius.min(on.of(7.0)),
            );
        }

        for (row, place) in self.shown.iter().enumerate().skip(self.first).take(rows) {
            self.entries[*place].draw(within(row), row == self.chosen, radius, on);
        }

        on.entered();

        if room.design == Design::Island {
            leave_island(on);
        }
    }
}

impl<T> Entry<T> {
    fn distance_from(&self, words: &str) -> Option<usize> {
        let text = self.text.to_lowercase();
        let about = self.about.to_lowercase();

        if words.trim().is_empty() {
            return Some(0);
        }

        if text.starts_with(words.trim()) {
            return Some(1);
        }

        let of_a_word = |word: &str| {
            if text
                .split(|letter: char| !letter.is_alphanumeric())
                .any(|start| start.starts_with(word))
            {
                Some(2)
            } else if text.contains(word) {
                Some(3)
            } else {
                about.contains(word).then_some(4)
            }
        };

        words
            .split_whitespace()
            .map(of_a_word)
            .collect::<Option<Vec<usize>>>()
            .and_then(|distances| distances.into_iter().max())
            .or_else(|| runs_through(&text, words).then_some(5))
    }

    fn draw(&self, row: Rect, is_chosen: bool, radius: f32, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let behind = if is_chosen { wear.lifted } else { wear.raised };
        let aside = on.of(ASIDE);
        let icon = Rect::new(row.x + aside, row.y, on.of(14.0), row.height);
        let left = icon.right() + on.of(9.0);

        let within = Rect {
            x: left,
            width: (row.right() - aside - left).max(0.0),
            ..row
        };

        on.icon_within(icon, 14.0, self.icon, wear.faint, behind);

        let taken = if self.chords.is_empty() {
            on.right(within, &self.about, Ink::of(wear.faint, behind).small())
        } else {
            let cap = if is_chosen { wear.raised } else { wear.lifted };

            draw_chords(&self.chords, within, cap, radius.min(on.of(4.0)), on);
            width_of_chords(&self.chords, on.measure)
        };

        on.left(
            Rect {
                width: (within.width - taken - aside).max(0.0),
                ..within
            },
            &self.text,
            Ink::of(wear.text, behind),
        );
    }
}

fn runs_through(text: &str, typed: &str) -> bool {
    let mut letters = text.chars();

    typed
        .chars()
        .filter(|letter| !letter.is_whitespace())
        .all(|wanted| letters.any(|letter| letter == wanted))
}

#[cfg(test)]
mod tests {
    use vibeterm_config::Design;
    use vibeterm_core::{Key, KeyEvent, Modifiers};
    use vibeterm_theme::Catalog;

    use super::{Entry, Palette, Picked};
    use crate::{
        Cover, Icon, Shape, Sketch, Tabs, Wear,
        overlay::tests::{WINDOW, measure, room},
    };

    fn entry(text: &str, about: &str) -> Entry<String> {
        Entry {
            means: text.to_owned(),
            icon: Icon::Terminal,
            text: text.to_owned(),
            about: about.to_owned(),
            chords: Vec::new(),
        }
    }

    fn palette() -> Palette<String> {
        Palette::of(vec![
            entry("Open a tab", "action"),
            entry("Close the tab", "action"),
            entry("Split to the right", "action"),
            entry("ruby-plum", "theme"),
            entry("Command marks", "Terminal"),
        ])
    }

    fn press(key: Key) -> KeyEvent {
        KeyEvent::pressed(key, Modifiers::NONE)
    }

    fn found(typed: &str) -> Vec<String> {
        let mut palette = palette();

        palette.insert(typed);
        palette
            .shown
            .iter()
            .map(|place| palette.entries[*place].text.clone())
            .collect()
    }

    #[test]
    fn what_is_typed_finds_the_nearest_first_by_words_and_by_letters() {
        assert_eq!(found("").len(), 5);
        assert_eq!(found("close"), ["Close the tab"]);
        assert_eq!(found("tab")[..2], ["Open a tab", "Close the tab"]);
        assert_eq!(found("right split"), ["Split to the right"]);
        assert_eq!(found("theme plum"), ["ruby-plum"]);
        assert_eq!(found("cmdmk"), ["Command marks"]);
        assert!(found("zzz").is_empty());
    }

    #[test]
    fn the_choice_goes_round_and_is_taken_by_enter() {
        let mut palette = palette();

        assert_eq!(palette.typed(&press(Key::Up)), Picked::Moved);
        assert_eq!(palette.chosen().unwrap(), "Command marks");
        assert_eq!(palette.typed(&press(Key::Down)), Picked::Moved);
        assert_eq!(
            palette.typed(&press(Key::Enter)),
            Picked::Taken("Open a tab".to_owned())
        );

        palette.insert("zzz");

        assert_eq!(palette.typed(&press(Key::Enter)), Picked::Nothing);
        assert_eq!(palette.typed(&press(Key::Down)), Picked::Moved);
        assert_eq!(palette.typed(&press(Key::Escape)), Picked::Left);
    }

    #[test]
    fn a_choice_out_of_sight_is_scrolled_to() {
        let entries = (0..40)
            .map(|number| entry(&number.to_string(), ""))
            .collect();
        let mut palette = Palette::of(entries);

        for _ in 0..12 {
            palette.typed(&press(Key::Down));
        }

        assert_eq!((palette.chosen, palette.first), (12, 4));

        palette.typed(&press(Key::Up));

        assert_eq!((palette.chosen, palette.first), (11, 4));

        palette.scroll(90);

        assert_eq!(palette.first, 31);
    }

    #[test]
    fn in_every_design_a_row_is_taken_where_it_is_and_a_press_outside_leaves() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let tabs = Tabs::with_one("one".to_owned());
        let measure = measure();

        for design in Design::ALL {
            let room = room(design, &tabs, Cover::Palette);
            let mut palette = palette();

            let laid = palette.laid_out(&room, &measure);
            let at = (laid.list.x + 40.0, laid.list.y + 1.5 * laid.row);
            let mut sketch = Sketch::new(&wear, &measure);

            assert_eq!(laid.card.shared_with(&WINDOW), laid.card, "{design:?}");
            assert!(palette.point(at.0, at.1, &room, &measure));
            assert!(!palette.point(at.0, at.1, &room, &measure));
            assert_eq!(
                palette.pressed(at.0, at.1, &room, &measure),
                Picked::Taken("Close the tab".to_owned()),
                "{design:?}"
            );
            assert_eq!(palette.pressed(990.0, 300.0, &room, &measure), Picked::Left);

            palette.draw(&room, &mut sketch);

            let written = sketch
                .shapes
                .iter()
                .filter(|shape| matches!(shape, Shape::Text { .. }))
                .count();

            assert!(written >= 11, "{design:?} {written}");
        }
    }
}
