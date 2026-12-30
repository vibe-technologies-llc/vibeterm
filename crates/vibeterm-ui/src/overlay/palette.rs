use std::ops::Range;

use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};

use super::{Room, draw_field};
use crate::{
    Along, Coming, Entrance, Glider, Icon, Ink, Measure, Moving, Rect, Sketch, TextField, Tint,
    keycaps::{draw_chords, width_of_chords},
};

const WIDTH: f32 = 560.0;
const HEAD: f32 = 46.0;
const ROW: f32 = 32.0;
const FOOT: f32 = 6.0;
const ASIDE: f32 = 16.0;
const MOST_ROWS: usize = 9;
const A_ROW_AFTER_ANOTHER: f32 = 0.022;
const UNLESS_TYPED: &str = "Type what to do, a tab, a setting or a theme";
const NOTHING: &str = "Nothing is called that";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry<T> {
    pub means: T,
    pub icon: Icon,
    pub text: String,
    pub about: String,
    pub chords: Vec<String>,
    pub marked: Option<Range<usize>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked<T> {
    Taken(T),
    Left,
    Moved,
    Nothing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Palette<T> {
    pub field: TextField,
    unless_typed: &'static str,
    nothing: &'static str,
    told: String,
    is_answered: bool,
    entries: Vec<Entry<T>>,
    shown: Vec<usize>,
    chosen: usize,
    scrolled: f32,
    rows: usize,
    is_opening: bool,
    is_at_once: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    card: Rect,
    field: Rect,
    icon: Rect,
    list: Rect,
    row: f32,
    scrolled: f32,
    most: f32,
}

impl<T: Clone> Palette<T> {
    pub fn of(entries: Vec<Entry<T>>) -> Self {
        Self {
            field: TextField::default(),
            unless_typed: UNLESS_TYPED,
            nothing: NOTHING,
            told: String::new(),
            is_answered: false,
            shown: (0..entries.len()).collect(),
            entries,
            chosen: 0,
            scrolled: 0.0,
            rows: MOST_ROWS,
            is_opening: true,
            is_at_once: false,
        }
    }

    pub fn answered(unless_typed: &'static str) -> Self {
        Self {
            unless_typed,
            nothing: "",
            is_answered: true,
            ..Self::of(Vec::new())
        }
    }

    pub fn answer(&mut self, entries: Vec<Entry<T>>, told: String, nothing: &'static str) {
        self.shown = (0..entries.len()).collect();
        self.entries = entries;
        self.told = told;
        self.nothing = nothing;
        self.chosen = 0;
        self.scrolled = 0.0;
        self.is_opening = false;
        self.is_at_once = true;
    }

    pub(crate) fn picked(&self) -> Option<&Entry<T>> {
        self.shown
            .get(self.chosen)
            .map(|place| &self.entries[*place])
    }

    pub fn chosen(&self) -> Option<&T> {
        self.shown
            .get(self.chosen)
            .map(|place| &self.entries[*place].means)
    }

    pub fn fit(&mut self, room: &Room, measure: &Measure) {
        self.rows = rows_in(room, measure);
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
            Key::Down | Key::Tab => self.step_down(last),
            Key::Letter('n') if is_control => self.step_down(last),
            Key::PageUp => self.step(self.chosen.saturating_sub(self.rows)),
            Key::PageDown => self.step((self.chosen + self.rows).min(last)),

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
        if self.is_answered {
            return;
        }

        let words = self.field.text.to_lowercase();
        let mut found: Vec<(usize, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(place, entry)| Some((entry.distance_from(&words)?, place)))
            .collect();

        found.sort_by_key(|(distance, _)| *distance);
        self.is_opening = false;
        self.is_at_once = true;
        self.shown = found.into_iter().map(|(_, place)| place).collect();
        self.chosen = 0;
        self.scrolled = 0.0;
    }

    fn step_down(&mut self, last: usize) {
        self.step(if self.chosen == last {
            0
        } else {
            self.chosen + 1
        });
    }

    fn step(&mut self, to: usize) {
        let least = (to + 1).saturating_sub(self.rows) as f32;

        self.is_at_once = to.abs_diff(self.chosen) > self.rows;
        self.chosen = to;
        self.scroll_to(self.scrolled.clamp(least, to as f32));
    }

    fn scroll_to(&mut self, scrolled: f32) {
        if scrolled != self.scrolled {
            self.is_opening = false;
            self.scrolled = scrolled;
        }
    }

    pub fn scroll(
        &mut self,
        by: f32,
        (x, y): (f32, f32),
        is_by_hand: bool,
        room: &Room,
        measure: &Measure,
    ) {
        let laid = self.laid_out(room, measure);

        self.is_at_once = is_by_hand;
        self.scroll_to((self.scrolled * laid.row + by).clamp(0.0, laid.most) / laid.row);

        if let Some(row) = self.row_at(x, y, room, measure) {
            self.chosen = row;
        }
    }

    pub fn holds(&self, x: f32, y: f32, room: &Room, measure: &Measure) -> bool {
        self.laid_out(room, measure).card.holds(x, y)
    }

    fn row_at(&self, x: f32, y: f32, room: &Room, measure: &Measure) -> Option<usize> {
        let laid = self.laid_out(room, measure);
        let row = ((y - laid.list.y + laid.scrolled) / laid.row) as usize;

        (laid.list.holds(x, y) && row < self.shown.len()).then_some(row)
    }

    pub fn point(&mut self, x: f32, y: f32, room: &Room, measure: &Measure) -> bool {
        match self.row_at(x, y, room, measure) {
            Some(row) if row != self.chosen => {
                self.is_at_once = false;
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
        let row = height_of_a_row(measure);
        let foot = measure.of(FOOT);

        let rows = self.shown.len().clamp(1, rows_in(room, measure));
        let most = self.shown.len().saturating_sub(rows) as f32 * row;
        let tall = rows as f32 * row;
        let height = head + tall + foot;

        let card = room.palette(WIDTH, height, measure);
        let aside = measure.of(ASIDE);

        let icon = Rect::new(card.x + aside, card.y, measure.of(14.0), head);
        let left = icon.right() + measure.of(9.0);

        Laid {
            card,
            icon,
            field: Rect::new(left, card.y, (card.right() - aside - left).max(0.0), head),
            list: Rect::new(card.x, card.y + head, card.width, tall),
            row,
            scrolled: (self.scrolled * row).round().min(most),
            most,
        }
    }

    pub fn draw(&self, room: &Room, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let laid = self.laid_out(room, on.measure);

        on.enter(Entrance::Palette, (0.0, -14.0));
        on.moving(Moving::Card {
            who: Glider::Palette,
            rect: laid.card,
            tint: Tint::solid(wear.raised),
            edge: wear.line,
            radius: on.of(10.0),
            width: on.thin(),
            reach: on.of(22.0),
        });
        on.moving(Moving::ClipTo(Glider::Palette));
        on.icon_within(laid.icon, 14.0, Icon::Search, wear.accent_ink, wear.raised);

        let taken = on.right(
            laid.field,
            &self.told,
            Ink::of(wear.faint, wear.raised).small(),
        );

        draw_field(
            &self.field,
            Rect {
                width: (laid.field.width - taken).max(0.0),
                ..laid.field
            },
            self.unless_typed,
            true,
            wear.raised,
            on,
        );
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
                self.nothing,
                Ink::of(wear.faint, wear.raised),
            );
        }

        self.draw_the_rows(&laid, on);
        on.scrolled(
            "palette",
            laid.list,
            (laid.scrolled, laid.most),
            self.is_at_once,
        );
        on.entered();
    }

    fn draw_the_rows(&self, laid: &Laid, on: &mut Sketch<'_>) {
        let beyond = laid.list.height;
        let first = ((laid.scrolled - beyond) / laid.row).max(0.0) as usize;
        let last = ((laid.scrolled + 2.0 * beyond) / laid.row).ceil() as usize;

        let seen = first..last.min(self.shown.len());
        let within = |row: usize| Rect {
            y: laid.list.y - laid.scrolled + laid.row * row as f32,
            height: laid.row,
            ..laid.list
        };
        let outer = on.clip_within(laid.list);

        on.come(Coming {
            reach: beyond,
            fades: false,
            is_held: self.is_at_once,
            is_there: true,
            ..Coming::from(Entrance::List, (0.0, 0.0)).at((0.0, -laid.scrolled))
        });

        if seen.contains(&self.chosen) {
            on.moving(Moving::Gliding {
                who: Glider::Picked,
                along: Along::Down,
                rect: within(self.chosen).inset(on.of(3.0)),
                tint: Tint::solid(on.wear.lifted),
                radius: on.of(7.0),
                is_held: self.is_at_once,
            });
        }

        for row in seen {
            let place = self.shown[row];

            on.come(Coming {
                fades: false,
                is_held: !self.is_opening,
                is_there: !self.is_opening,
                ..Coming::from(Entrance::Row(place as u64), (0.0, -on.of(6.0)))
                    .after(A_ROW_AFTER_ANOTHER * row as f32)
            });
            self.entries[place].draw(within(row), row == self.chosen, on);
            on.entered();
        }

        on.entered();
        on.clip_to(outer);
    }
}

fn height_of_a_row(measure: &Measure) -> f32 {
    measure.of(ROW).max(measure.plain.height)
}

fn rows_in(room: &Room, measure: &Measure) -> usize {
    let row = height_of_a_row(measure);
    let left = (room.window.height - measure.of(HEAD)) / row;

    (left as usize).saturating_sub(3).clamp(1, MOST_ROWS)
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

    fn draw(&self, row: Rect, is_chosen: bool, on: &mut Sketch<'_>) {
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

            draw_chords(&self.chords, within, cap, on.of(4.0), on);
            width_of_chords(&self.chords, on.measure)
        };

        let text = Rect {
            width: (within.width - taken - aside).max(0.0),
            ..within
        };

        if let Some(marked) = &self.marked {
            self.draw_the_mark(marked, text, on);
        }

        on.left(text, &self.text, Ink::of(wear.text, behind));
    }
}

impl<T> Entry<T> {
    fn draw_the_mark(&self, marked: &Range<usize>, within: Rect, on: &mut Sketch<'_>) {
        let up_to = |count: usize| {
            let start: String = self.text.chars().take(count).collect();

            on.measure.width_of(&start)
        };
        let (left, right) = (up_to(marked.start), up_to(marked.end));
        let tall = on.measure.plain.height;

        let mark = Rect::new(
            within.x + left,
            within.y + ((within.height - tall) / 2.0).round(),
            right - left,
            tall,
        )
        .shared_with(&within);

        on.faded(mark, on.wear.accent_ink, 0.3, on.of(3.0));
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
    use vibeterm_core::{Key, KeyEvent, Modifiers};
    use vibeterm_theme::Catalog;

    use super::{Entry, Palette, Picked};
    use crate::{
        Entrance, Icon, Moving, Rect, Room, Shape, Sketch, Tabs, Wear,
        overlay::tests::{WINDOW, measure, room},
    };

    fn entry(text: &str, about: &str) -> Entry<String> {
        Entry {
            means: text.to_owned(),
            icon: Icon::Terminal,
            text: text.to_owned(),
            about: about.to_owned(),
            chords: Vec::new(),
            marked: None,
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
    fn the_field_of_the_palette_takes_the_keys_by_grapheme() {
        let mut palette = palette();

        palette.insert("ae\u{301}");
        palette.typed(&press(Key::Backspace));

        assert_eq!(palette.field.text, "a");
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
    fn ctrl_n_and_ctrl_p_go_round_as_the_arrows_do() {
        let mut palette = palette();
        let held = |letter| KeyEvent::pressed(Key::Letter(letter), Modifiers::CONTROL);

        palette.typed(&held('p'));

        assert_eq!(palette.chosen().unwrap(), "Command marks");

        palette.typed(&held('n'));

        assert_eq!(palette.chosen().unwrap(), "Open a tab");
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

        assert_eq!((palette.chosen, palette.scrolled), (12, 4.0));

        palette.typed(&press(Key::Up));

        assert_eq!((palette.chosen, palette.scrolled), (11, 4.0));

        let room = room(&Tabs::with_one("one".to_owned()), None);

        palette.scroll(9000.0, (0.0, 0.0), false, &room, &measure());

        assert_eq!((palette.chosen, palette.scrolled), (11, 31.0));
    }

    #[test]
    fn the_wheel_moves_the_list_by_pixels_and_chooses_what_is_under_the_pointer() {
        let entries = (0..40)
            .map(|number| entry(&number.to_string(), ""))
            .collect();
        let mut palette = Palette::of(entries);
        let room = room(&Tabs::with_one("one".to_owned()), None);
        let measure = measure();

        let laid = palette.laid_out(&room, &measure);
        let at = (laid.list.x + 40.0, laid.list.y + 1.5 * laid.row);

        for _ in 0..8 {
            palette.scroll(0.25 * laid.row, at, true, &room, &measure);
        }

        assert_eq!((palette.chosen, palette.scrolled), (3, 2.0));

        for _ in 0..10 {
            palette.scroll(0.4, at, true, &room, &measure);
        }

        assert_eq!(
            palette.laid_out(&room, &measure).scrolled,
            2.0 * laid.row + 4.0
        );
    }

    #[test]
    fn a_row_scrolled_to_is_there_at_once_and_only_an_opening_brings_them_in() {
        let entries = (0..40)
            .map(|number| entry(&number.to_string(), ""))
            .collect();
        let mut palette = Palette::of(entries);
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let room = room(&Tabs::with_one("one".to_owned()), None);
        let measure = measure();

        let rows = |palette: &Palette<String>| {
            let mut sketch = Sketch::new(&wear, &measure);

            palette.draw(&room, &mut sketch);
            sketch
                .shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Moving(Moving::Enter(coming))
                        if matches!(coming.who, Entrance::Row(_)) =>
                    {
                        Some((coming.is_there, coming.fades))
                    }

                    _ => None,
                })
                .collect::<Vec<_>>()
        };

        assert!(rows(&palette).iter().all(|row| *row == (false, false)));

        palette.scroll(40.0, (0.0, 0.0), false, &room, &measure);

        let scrolled = rows(&palette);

        assert!(scrolled.len() > palette.rows);
        assert!(scrolled.iter().all(|row| *row == (true, false)));
    }

    #[test]
    fn a_choice_stays_in_sight_in_a_window_with_room_for_few_rows() {
        let entries = (0..30)
            .map(|number| entry(&number.to_string(), ""))
            .collect();
        let mut palette = Palette::of(entries);
        let whole = room(&Tabs::with_one("one".to_owned()), None);
        let low = Room {
            window: Rect {
                height: 300.0,
                ..whole.window
            },
            ..whole
        };

        palette.fit(&low, &measure());

        for _ in 0..8 {
            palette.typed(&press(Key::Down));
        }

        let laid = palette.laid_out(&low, &measure());
        let rows = (laid.list.height / laid.row).round() as usize;

        assert!(rows < 8);
        assert_eq!(palette.scrolled, (palette.chosen + 1 - rows) as f32);

        palette.scroll(9000.0, (0.0, 0.0), false, &low, &measure());

        assert_eq!(palette.scrolled, (30 - rows) as f32);
    }

    #[test]
    fn a_row_is_taken_where_it_is_and_a_press_outside_leaves() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let tabs = Tabs::with_one("one".to_owned());
        let measure = measure();

        let room = room(&tabs, None);
        let mut palette = palette();

        let laid = palette.laid_out(&room, &measure);
        let at = (laid.list.x + 40.0, laid.list.y + 1.5 * laid.row);
        let mut sketch = Sketch::new(&wear, &measure);

        assert_eq!(laid.card.shared_with(&WINDOW), laid.card);
        assert!(palette.point(at.0, at.1, &room, &measure));
        assert!(!palette.point(at.0, at.1, &room, &measure));
        assert_eq!(
            palette.pressed(at.0, at.1, &room, &measure),
            Picked::Taken("Close the tab".to_owned())
        );
        assert_eq!(palette.pressed(990.0, 300.0, &room, &measure), Picked::Left);

        palette.draw(&room, &mut sketch);

        let written = sketch
            .shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Text { .. }))
            .count();

        assert!(written >= 11, "{written}");
    }

    #[test]
    fn what_is_answered_from_outside_is_shown_as_it_is_given() {
        let mut palette = Palette::answered("Type");

        palette.insert("no such thing");
        palette.answer(
            vec![entry("one", ""), entry("two", "")],
            "2 in 1 tab".to_owned(),
            "",
        );

        assert_eq!(palette.chosen().map(String::as_str), Some("one"));

        palette.typed(&KeyEvent::pressed(Key::Down, Modifiers::NONE));

        assert_eq!(palette.chosen().map(String::as_str), Some("two"));
    }
}
