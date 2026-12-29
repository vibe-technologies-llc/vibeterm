mod aloud;
mod controls;
mod face;
mod fields;
mod list;
mod page;
mod specimen;

use controls::{Style, copy_in, options_in, steps, track_of};
use face::Face;
use fields::{Control, Field, is_of};
use list::{Choices, Listed, Open, Sought as Words, draw_choices, draw_search, draw_the_card};
use page::{Asked as Sought, Page};
use vibeterm_config::{Change, Chord, Config, Said, Themes};
use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};
use vibeterm_theme::Theme;

use crate::{
    Along, Glider, Lettered, Measure, Moving, Rect, Room, Sketch, TextField, Tint, mixed,
    sketch::named,
};

const A_PAGE: usize = 9;

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Section {
    #[default]
    Appearance,
    Font,
    Cursor,
    Window,
    Terminal,
    Keys,
}

impl Section {
    pub const ALL: [Self; 6] = [
        Self::Appearance,
        Self::Font,
        Self::Cursor,
        Self::Window,
        Self::Terminal,
        Self::Keys,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Font => "Font",
            Self::Cursor => "Cursor",
            Self::Window => "Window",
            Self::Terminal => "Terminal",
            Self::Keys => "Keys",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Change(Change),
    CopyTheme(String),
    Leave,
}

const FAMILY: &str = "font.family";
const SIZE: &str = "font.size";
const INTERFACE: &str = "font.interface";
const WEIGHT: &str = "font.weight";
const BOLD_WEIGHT: &str = "font.bold-weight";
const LETTER_SPACING: &str = "font.letter-spacing";
const LINE_SPACING: &str = "font.line-spacing";

#[derive(Clone, Copy, Debug)]
pub struct Told<'a> {
    pub config: &'a Config,
    pub themes: &'a [(String, Theme)],
    pub theme: &'a Theme,
    pub families: &'a [String],
    pub interface_families: &'a [String],
    pub is_dark: bool,
}

impl<'a> Told<'a> {
    fn families_for(&self, key: &str) -> &'a [String] {
        if key == INTERFACE {
            self.interface_families
        } else {
            self.families
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Around<'a> {
    pub room: Room,
    pub told: Told<'a>,
    pub measure: &'a Measure,
}

#[derive(Clone, Debug, PartialEq)]
enum Doing {
    Text {
        key: String,
        field: TextField,
    },
    Chord {
        key: String,
    },
    List {
        key: String,
        typed: TextField,
        at: usize,
        scrolled: Option<f32>,
    },
    Number {
        key: String,
        typed: TextField,
        is_all_taken: bool,
    },
    Fonts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Seek,
    Nav(Section),
    Undo(usize),
    Option(usize, usize),
    Less(usize),
    More(usize),
    Slider(usize),
    Value(usize),
    Listed(usize),
    Search,
    Family(usize, usize),
    Card(usize, usize),
    Copy(usize, usize),
    Control(usize),
    Row(usize),
    Nothing,
}

impl Hit {
    fn place(self) -> Option<usize> {
        match self {
            Self::Undo(place)
            | Self::Option(place, _)
            | Self::Less(place)
            | Self::More(place)
            | Self::Slider(place)
            | Self::Value(place)
            | Self::Family(place, _)
            | Self::Card(place, _)
            | Self::Copy(place, _)
            | Self::Control(place)
            | Self::Row(place) => Some(place),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel {
    section: Section,
    focused: Option<usize>,
    card: usize,
    is_among_the_cards: bool,
    scrolled: f32,
    families_scrolled: Option<f32>,
    tried: Option<(String, f64)>,
    stepping: Option<(String, f64)>,
    fonts: TextField,
    is_led_by_keys: bool,
    seek: TextField,
    struck: Option<Chord>,
    doing: Option<Doing>,
    hover: Option<Hit>,
    sliding: Option<String>,
    is_scrolled_by_hand: bool,
}

impl Panel {
    pub fn is_typing(&self) -> bool {
        matches!(self.doing, Some(Doing::Chord { .. }))
    }

    pub fn is_sliding(&self) -> bool {
        self.sliding.is_some() || self.stepping.is_some()
    }

    fn is_seeking(&self) -> bool {
        self.struck.is_some() || !self.seek.text.trim().is_empty()
    }

    fn shown_section(&self) -> Option<Section> {
        (!self.is_seeking()).then_some(self.section)
    }

    fn lettered(&self, fields: &[Field], told: &Told<'_>) -> (Lettered, bool) {
        let font = &told.config.font;
        let as_tried = |key: &str, worn: f64| {
            self.tried
                .as_ref()
                .filter(|(tried, _)| tried == key)
                .map_or(worn, |(_, value)| *value)
        };

        let listed = fields.iter().enumerate().find_map(|(place, field)| {
            if field.key != FAMILY {
                return None;
            }

            match &field.control {
                Control::Pick(families, chosen) => Some((place, families, chosen)),
                _ => None,
            }
        });
        let tried = listed.and_then(|(place, families, _)| match self.hover {
            Some(Hit::Family(_, row)) => families.get(row),
            _ if self.focused == Some(place) => families.get(self.card),
            _ => None,
        });
        let chosen = listed.map_or("", |(.., chosen)| chosen.as_str());

        let family = tried.map_or(chosen, String::as_str);

        let lettered = Lettered {
            family: family.into(),
            points: as_tried(SIZE, font.size.points().into()) as f32,
            weight: as_tried(WEIGHT, font.weight.weight().into()) as u16,
            bold_weight: as_tried(BOLD_WEIGHT, font.bold_weight.weight().into()) as u16,
            bold: font.bold.as_deref().map(Into::into),
            features: font.features.as_slice().into(),
            letter_spacing: as_tried(LETTER_SPACING, font.letter_spacing.pixels().into()) as f32,
            line_spacing: as_tried(LINE_SPACING, font.line_spacing.pixels().into()) as f32,
            joins: font.ligatures,
        };

        let is_slid = self.sliding.is_some() && self.tried.is_some();

        (lettered, family == chosen && !is_slid)
    }

    fn fields(&self, around: &Around<'_>) -> Vec<Field> {
        let told = &around.told;

        let words = self.seek.text.trim();
        let has_the_words = |name: &str| name.to_lowercase().contains(&words.to_lowercase());

        let listed = match self.shown_section() {
            Some(section) => fields::of(section, told),
            None => fields::all(told),
        };

        let fonts = self.shown_section().map_or("", |_| self.fonts.text.trim());

        listed
            .into_iter()
            .map(|field| match (&self.tried, field.control) {
                (Some((key, value)), control) if *key == field.key => Field {
                    control: control.at_the_value(*value),
                    ..field
                },

                (_, Control::Pick(families, chosen))
                    if field.key == FAMILY && !fonts.is_empty() =>
                {
                    Field {
                        control: Control::Pick(
                            matching(&families, fonts).into_iter().cloned().collect(),
                            chosen,
                        ),
                        ..field
                    }
                }

                (_, control) => Field { control, ..field },
            })
            .filter_map(|field| {
                if let Some(struck) = self.struck {
                    return field.is_struck_by(struck).then_some(field);
                }

                if words.is_empty() || field.answers_to(words) {
                    return Some(field);
                }

                let control = match field.control {
                    Control::Themes(names) => Control::Themes(
                        names
                            .into_iter()
                            .filter(|name| has_the_words(&told.themes[*name].0))
                            .collect(),
                    ),

                    Control::Pick(families, chosen) if field.key == FAMILY => Control::Pick(
                        families
                            .into_iter()
                            .filter(|family| has_the_words(family))
                            .collect(),
                        chosen,
                    ),

                    _ => return None,
                };

                let has_none = matches!(&control, Control::Themes(names) if names.is_empty())
                    || matches!(&control, Control::Pick(families, _) if families.is_empty());

                (!has_none).then_some(Field { control, ..field })
            })
            .collect()
    }

    fn page(&self, fields: &[Field], around: &Around<'_>) -> Page {
        Page::of(
            &Sought {
                fields,
                section: self.shown_section(),
                scrolled: self.scrolled,
                families_scrolled: self.families_scrolled,
            },
            around,
        )
    }

    pub fn scroll(&mut self, by: f32, (x, y): (f32, f32), is_by_hand: bool, around: &Around<'_>) {
        let fields = self.fields(around);
        let page = self.page(&fields, around);

        if let Some(listed) = self.listed(&fields, &page, around) {
            if listed.whole.holds(x, y)
                && let Some(Doing::List { scrolled, .. }) = &mut self.doing
            {
                *scrolled = Some((listed.rows.scrolled + by).clamp(0.0, listed.rows.most));
            }

            return;
        }

        if let Some(families) = page
            .families
            .filter(|families| families.most > 0.0 && families.within.holds(x, y))
        {
            self.families_scrolled = Some((families.scrolled + by).clamp(0.0, families.most));
            self.is_scrolled_by_hand = is_by_hand;
            return;
        }

        self.scrolled = (page.scrolled + by).clamp(0.0, page.most);
        self.is_scrolled_by_hand = is_by_hand;
    }

    pub fn typed(&mut self, event: &KeyEvent, around: &Around<'_>) -> Vec<Asked> {
        if event.stroke == Stroke::Release {
            return Vec::new();
        }

        self.hover = None;
        self.is_scrolled_by_hand = false;

        if let Some(doing) = self.doing.take() {
            return self.go_on(doing, event, around);
        }

        if let Key::Held(_) = event.key {
            return Vec::new();
        }

        self.is_led_by_keys = true;

        let fields = self.fields(around);
        let focused = self.focused.and_then(|place| fields.get(place));
        let held = event.modifiers.without_locks();
        let is_a_chord =
            !(held & !Modifiers::SHIFT).is_empty() || matches!(event.key, Key::Function(_));

        if is_a_chord && !self.edits_what_is_sought(event) {
            if let Some(Control::Themes(names)) = focused.map(|field| &field.control)
                && held == Modifiers::CONTROL
                && event.key == Key::Letter('c')
            {
                return self.copied(names, &around.told);
            }

            self.strike(Chord::new(held, event.key));
            return Vec::new();
        }

        let asked = match event.key {
            Key::Escape if self.is_seeking() => {
                self.seek_nothing();
                Vec::new()
            }

            Key::Escape => vec![Asked::Leave],

            Key::Tab => {
                self.go_to_the_next(held.has(Modifiers::SHIFT));
                return Vec::new();
            }

            Key::Up | Key::Down | Key::PageUp | Key::PageDown => {
                self.go(event.key, &fields, around);
                Vec::new()
            }

            Key::Left | Key::Right => {
                let by = if event.key == Key::Left { -1.0 } else { 1.0 };

                match focused {
                    Some(field) => self.turn(field, by),
                    None => Vec::new(),
                }
            }

            Key::Delete if focused.is_some_and(|field| field.is_said) => focused
                .map(|field| Asked::Change(Change::of(&field.key, Said::AsMade)))
                .into_iter()
                .collect(),

            Key::Enter => match focused {
                Some(field) => self.press(field, around),

                None => {
                    self.focused = (!fields.is_empty()).then_some(0);
                    Vec::new()
                }
            },

            Key::Letter(' ') if self.focused.is_some() && !self.is_seeking() => {
                focused.map_or_else(Vec::new, |field| self.press(field, around))
            }

            _ => {
                self.struck = None;

                if self.seek.typed(event) {
                    self.focused = None;
                    self.is_among_the_cards = false;
                    self.card = 0;
                    self.scrolled = 0.0;
                }

                return Vec::new();
            }
        };

        self.show_the_focused(around);
        asked
    }

    fn edits_what_is_sought(&self, event: &KeyEvent) -> bool {
        !self.seek.text.is_empty()
            && event.modifiers.without_locks() == Modifiers::CONTROL
            && matches!(event.key, Key::Backspace | Key::Left | Key::Right)
    }

    fn strike(&mut self, chord: Chord) {
        if chord.to_string().parse::<Chord>().is_ok() {
            self.seek = TextField::default();
            self.struck = Some(chord);
            self.focused = None;
            self.scrolled = 0.0;
        }
    }

    fn seek_nothing(&mut self) {
        self.seek = TextField::default();
        self.struck = None;
        self.focused = None;
        self.is_among_the_cards = false;
        self.scrolled = 0.0;
    }

    fn go_to_the_next(&mut self, is_back: bool) {
        let place = Section::ALL
            .iter()
            .position(|section| *section == self.section)
            .unwrap_or(0);
        let step = if is_back { Section::ALL.len() - 1 } else { 1 };

        self.go_to(Section::ALL[(place + step) % Section::ALL.len()]);
    }

    fn go_to(&mut self, section: Section) {
        self.seek_nothing();
        self.card = 0;
        self.fonts = TextField::default();
        self.families_scrolled = None;
        self.section = section;
    }

    fn go(&mut self, key: Key, fields: &[Field], around: &Around<'_>) {
        if fields.is_empty() {
            return;
        }

        let page = self.page(fields, around);
        let is_down = matches!(key, Key::Down | Key::PageDown);
        let steps = if matches!(key, Key::PageUp | Key::PageDown) {
            A_PAGE
        } else {
            1
        };

        for _ in 0..steps {
            if !self.step(is_down, fields, &page) {
                break;
            }
        }
    }

    fn step(&mut self, is_down: bool, fields: &[Field], page: &Page) -> bool {
        let Some(place) = self.focused else {
            if is_down {
                self.enter(0, true, fields, page);
            }

            return is_down;
        };

        let place = place.min(fields.len() - 1);
        let cards = page.cards_of(place);

        if cards.count > 0 {
            if is_down && self.card + cards.across < cards.count {
                self.card += cards.across;
                self.focused = Some(place);
                self.is_among_the_cards = true;
                return true;
            }

            if !is_down && self.card >= cards.across {
                self.card -= cards.across;
                return true;
            }
        }

        if is_down {
            if place + 1 == fields.len() {
                return false;
            }

            self.enter(place + 1, true, fields, page);
        } else if place > 0 {
            self.enter(place - 1, false, fields, page);
        } else {
            self.focused = None;
            self.is_among_the_cards = false;
            return false;
        }

        true
    }

    fn enter(&mut self, place: usize, is_from_above: bool, fields: &[Field], page: &Page) {
        let cards = page.cards_of(place);
        let worn = match &fields[place].control {
            Control::Pick(options, chosen) if cards.count > 0 => {
                options.iter().position(|option| option == chosen)
            }

            _ => None,
        };

        self.focused = Some(place);
        self.is_among_the_cards = cards.count > 0;
        self.card = match worn {
            Some(worn) => worn,
            None if is_from_above => 0,
            None => cards.count.saturating_sub(1),
        };
    }

    fn turn(&mut self, field: &Field, by: f64) -> Vec<Asked> {
        let listed = match &field.control {
            Control::Themes(names) => Some(names.len()),
            Control::Pick(families, _) if field.key == FAMILY => Some(families.len()),
            _ => None,
        };

        if let Some(count) = listed {
            self.card = if by > 0.0 {
                (self.card + 1).min(count.saturating_sub(1))
            } else {
                self.card.saturating_sub(1)
            };
            return Vec::new();
        }

        if let Control::Pick(options, chosen) = &field.control {
            let place = options.iter().position(|option| option == chosen);
            let next = match place {
                Some(place) if by < 0.0 => place.checked_sub(1),
                Some(place) => Some(place + 1),
                None => Some(0),
            };

            return next
                .and_then(|next| options.get(next))
                .map(|family| changed(&field.key, Said::Text(family.clone())))
                .into_iter()
                .collect();
        }

        field
            .control
            .stepped(by)
            .map(|said| changed(&field.key, said))
            .into_iter()
            .collect()
    }

    fn press(&mut self, field: &Field, around: &Around<'_>) -> Vec<Asked> {
        let key = field.key.clone();

        self.doing = match &field.control {
            Control::Switch { turned, .. } => return vec![changed(&key, turned.clone())],

            Control::Choice(options, chosen) => {
                let next = (chosen + 1) % options.len();

                return vec![changed(&key, options[next].1.clone())];
            }

            Control::Text(text, _) => Some(Doing::Text {
                key,
                field: TextField::with(text),
            }),

            Control::Chords(_) => Some(Doing::Chord { key }),

            Control::Pick(options, _) if field.key == FAMILY => {
                return options
                    .get(self.card)
                    .map(|family| changed(&key, Said::Text(family.clone())))
                    .into_iter()
                    .collect();
            }

            Control::Pick(options, chosen) => Some(Doing::List {
                key,
                typed: TextField::default(),
                at: options
                    .iter()
                    .position(|option| option == chosen)
                    .unwrap_or(0),
                scrolled: None,
            }),

            Control::Themes(names) => {
                return names
                    .get(self.card)
                    .and_then(|name| worn(*name, &around.told))
                    .into_iter()
                    .collect();
            }

            control @ Control::Number { .. } => Some(Doing::Number {
                key,
                typed: TextField::with(&control.written()),
                is_all_taken: true,
            }),
        };

        Vec::new()
    }

    fn go_on(&mut self, doing: Doing, event: &KeyEvent, around: &Around<'_>) -> Vec<Asked> {
        match doing {
            Doing::Text { key, mut field } => match event.key {
                Key::Escape => Vec::new(),
                Key::Enter | Key::Tab => vec![Asked::Change(text_change(&key, &field.text))],

                _ => {
                    field.typed(event);
                    self.doing = Some(Doing::Text { key, field });
                    Vec::new()
                }
            },

            Doing::Chord { key } => {
                let held = event.modifiers.without_locks();

                match event.key {
                    Key::Held(_) => {
                        self.doing = Some(Doing::Chord { key });
                        Vec::new()
                    }

                    Key::Escape if held.is_empty() => Vec::new(),

                    Key::Backspace if held.is_empty() => {
                        vec![changed(&key, Said::Several(Vec::new()))]
                    }

                    pressed => {
                        let chord = Chord::new(held, pressed).to_string();

                        if chord.parse::<Chord>().is_err() {
                            return Vec::new();
                        }

                        vec![changed(&key, Said::Text(chord))]
                    }
                }
            }

            Doing::List {
                key,
                mut typed,
                mut at,
                ..
            } => {
                let options = matching(around.told.families_for(&key), &typed.text);
                let last = options.len().saturating_sub(1);

                match event.key {
                    Key::Escape => return Vec::new(),

                    Key::Enter => {
                        return options
                            .get(at)
                            .map(|family| changed(&key, Said::Text((*family).clone())))
                            .into_iter()
                            .collect();
                    }

                    Key::Down | Key::Tab => at = (at + 1).min(last),
                    Key::Up => at = at.saturating_sub(1),
                    Key::PageDown => at = (at + A_PAGE).min(last),
                    Key::PageUp => at = at.saturating_sub(A_PAGE),

                    _ => {
                        if typed.typed(event) {
                            at = 0;
                        }
                    }
                }

                self.doing = Some(Doing::List {
                    key,
                    typed,
                    at,
                    scrolled: Some(0.0),
                });
                self.show_the_listed(around);
                Vec::new()
            }

            Doing::Number {
                key,
                typed,
                is_all_taken,
            } => self.write_a_number(key, typed, is_all_taken, event, around),

            Doing::Fonts => self.seek_a_font(event, around),
        }
    }

    pub fn take_text(&mut self, text: &str) {
        match &mut self.doing {
            Some(Doing::Text { field, .. } | Doing::List { typed: field, .. }) => {
                field.insert(text);
            }

            Some(Doing::Number {
                typed,
                is_all_taken,
                ..
            }) => {
                if std::mem::take(is_all_taken) {
                    *typed = TextField::default();
                }

                typed.insert(text);
            }

            Some(Doing::Fonts) => {
                self.fonts.insert(text);
                self.show_the_first_font();
            }

            Some(Doing::Chord { .. }) => {}

            None => {
                self.struck = None;
                self.focused = None;
                self.seek.insert(text);
            }
        }
    }

    fn copied(&self, names: &[usize], told: &Told<'_>) -> Vec<Asked> {
        names
            .get(self.card)
            .and_then(|name| told.themes.get(*name))
            .map(|(name, _)| Asked::CopyTheme(name.clone()))
            .into_iter()
            .collect()
    }

    fn hit(
        &self,
        x: f32,
        y: f32,
        fields: &[Field],
        page: &Page,
        around: &Around<'_>,
    ) -> Option<Hit> {
        let measure = around.measure;

        if !page.whole.holds(x, y) {
            return None;
        }

        if page.seek.holds(x, y) {
            return Some(Hit::Seek);
        }

        if let Some((section, _)) = page.sections.iter().find(|(_, rect)| rect.holds(x, y)) {
            return Some(Hit::Nav(*section));
        }

        if !page.view.holds(x, y) {
            return Some(Hit::Nothing);
        }

        if page.search.is_some_and(|search| search.holds(x, y)) {
            return Some(Hit::Search);
        }

        if let Some(families) = page.families.filter(|families| families.within.holds(x, y)) {
            return Some(
                families
                    .at(x, y)
                    .map_or(Hit::Nothing, |row| Hit::Family(families.place, row)),
            );
        }

        let hit = fields
            .iter()
            .zip(&page.items)
            .enumerate()
            .find_map(|(place, (field, item))| {
                if field.is_said && item.undo.holds(x, y) {
                    return Some(Hit::Undo(place));
                }

                if let Some((card, rect)) = item.cards.all().find(|(_, rect)| rect.holds(x, y)) {
                    return Some(if copy_in(rect, measure).holds(x, y) {
                        Hit::Copy(place, card)
                    } else {
                        Hit::Card(place, card)
                    });
                }

                if item.control.holds(x, y) {
                    return Some(hit_in(place, field, item.control, (x, y), measure));
                }

                item.row.holds(x, y).then_some(Hit::Row(place))
            });

        hit.or(Some(Hit::Nothing))
    }

    pub fn holds(&self, x: f32, y: f32, around: &Around<'_>) -> bool {
        let fields = self.fields(around);
        let page = self.page(&fields, around);

        self.listed(&fields, &page, around)
            .is_some_and(|listed| listed.whole.holds(x, y))
            || self.hit(x, y, &fields, &page, around).is_some()
    }

    pub fn point(&mut self, at: Option<(f32, f32)>, around: &Around<'_>) -> bool {
        let hover = at.and_then(|(x, y)| {
            let fields = self.fields(around);
            let page = self.page(&fields, around);

            if let Some(listed) = self.listed(&fields, &page, around) {
                let row = listed.rows.at(x, y).map(Hit::Listed);

                return row.or_else(|| listed.search.holds(x, y).then_some(Hit::Search));
            }

            self.hit(x, y, &fields, &page, around)
        });
        let has_changed = hover != self.hover;

        self.hover = hover;
        has_changed
    }

    pub fn is_over_a_control(&self) -> bool {
        !matches!(
            self.hover,
            None | Some(Hit::Nothing | Hit::Row(_) | Hit::Seek | Hit::Search | Hit::Value(_))
        )
    }

    pub fn is_over_what_is_typed(&self) -> bool {
        matches!(self.hover, Some(Hit::Seek | Hit::Search | Hit::Value(_)))
    }

    pub fn is_a_slider_at(&self, x: f32, y: f32, around: &Around<'_>) -> bool {
        let fields = self.fields(around);
        let page = self.page(&fields, around);

        self.listed(&fields, &page, around).is_none()
            && matches!(self.hit(x, y, &fields, &page, around), Some(Hit::Slider(_)))
    }

    pub fn pressed(&mut self, x: f32, y: f32, around: &Around<'_>) -> Vec<Asked> {
        let fields = self.fields(around);
        let page = self.page(&fields, around);

        self.is_scrolled_by_hand = false;

        self.is_led_by_keys = false;

        if let Some(listed) = self.listed(&fields, &page, around) {
            if listed.search.holds(x, y) {
                return Vec::new();
            }

            let Some(Doing::List { key, typed, .. }) = self.doing.take() else {
                return Vec::new();
            };

            return listed
                .rows
                .at(x, y)
                .and_then(|row| {
                    matching(around.told.families_for(&key), &typed.text)
                        .get(row)
                        .map(|family| changed(&key, Said::Text((*family).clone())))
                })
                .into_iter()
                .collect();
        }

        let hit = self.hit(x, y, &fields, &page, around);

        let mut asked = match self.doing.take() {
            Some(Doing::Text { key, field })
                if hit
                    .and_then(Hit::place)
                    .and_then(|place| fields.get(place))
                    .map(|field| &field.key)
                    != Some(&key) =>
            {
                vec![Asked::Change(text_change(&key, &field.text))]
            }

            Some(doing @ Doing::Text { .. }) => {
                self.doing = Some(doing);
                return Vec::new();
            }

            Some(Doing::Number { key, typed, .. }) => {
                let pressed = hit.and_then(Hit::place).and_then(|place| fields.get(place));
                let is_the_same = pressed.is_some_and(|field| field.key == key);

                if is_the_same && matches!(hit, Some(Hit::Value(_))) {
                    self.doing = Some(Doing::Number {
                        key,
                        typed,
                        is_all_taken: false,
                    });
                    return Vec::new();
                }

                let asked = number_written(&key, &typed.text, &fields);

                if is_the_same {
                    return asked;
                }

                asked
            }

            _ => Vec::new(),
        };

        let Some(hit) = hit else {
            return asked;
        };

        if let Some(place) = hit.place() {
            self.focused = Some(place);
            self.is_among_the_cards =
                matches!(hit, Hit::Card(..) | Hit::Copy(..) | Hit::Family(..));
        }

        let field = hit.place().and_then(|place| fields.get(place));

        match (hit, field) {
            (Hit::Nav(section), _) => self.go_to(section),

            (Hit::Seek, _) => {
                self.focused = None;
                self.is_among_the_cards = false;
            }

            (Hit::Undo(_), Some(field)) => asked.push(changed(&field.key, Said::AsMade)),

            (Hit::Option(_, option), Some(field)) => {
                asked.extend(option_chosen(field, option));
            }

            (Hit::Search, _) => self.doing = Some(Doing::Fonts),
            (Hit::Value(_), Some(field)) => asked.extend(self.press(field, around)),

            (Hit::Less(_), Some(field)) => {
                self.stepping = Some((field.key.clone(), -1.0));
                self.step_on(around);
            }

            (Hit::More(_), Some(field)) => {
                self.stepping = Some((field.key.clone(), 1.0));
                self.step_on(around);
            }

            (Hit::Slider(place), Some(field)) => {
                self.sliding = Some(field.key.clone());

                if let Some(asked_for) = self.slide(field, page.items[place].control, x, around) {
                    asked.push(asked_for);
                }
            }

            (Hit::Card(_, card), Some(field)) => {
                self.card = card;

                if let Control::Themes(names) = &field.control {
                    asked.extend(names.get(card).and_then(|name| worn(*name, &around.told)));
                }
            }

            (Hit::Copy(_, card), Some(field)) => {
                self.card = card;

                if let Control::Themes(names) = &field.control {
                    asked.extend(self.copied(names, &around.told));
                }
            }

            (Hit::Family(_, row), Some(field)) => {
                self.card = row;
                asked.extend(self.press(field, around));
            }

            (Hit::Control(_), Some(field)) => asked.extend(self.press(field, around)),
            _ => {}
        }

        asked
    }

    pub fn slid(&mut self, x: f32, around: &Around<'_>) -> Vec<Asked> {
        let Some(key) = self.sliding.clone() else {
            return Vec::new();
        };
        let fields = self.fields(around);
        let page = self.page(&fields, around);

        fields
            .iter()
            .zip(&page.items)
            .find(|(field, _)| field.key == key)
            .and_then(|(field, item)| self.slide(field, item.control, x, around))
            .into_iter()
            .collect()
    }

    fn slide(
        &mut self,
        field: &Field,
        control: Rect,
        x: f32,
        around: &Around<'_>,
    ) -> Option<Asked> {
        let track = track_of(control, around.measure);
        let share = f64::from((x - track.x) / track.width);
        let wanted = field.control.at_a_share(share)?;

        if field.key != SIZE {
            return Some(changed(&field.key, wanted));
        }

        if let Said::Fraction(points) = wanted {
            self.tried = Some((field.key.clone(), points));
        }

        None
    }

    pub fn step_on(&mut self, around: &Around<'_>) -> bool {
        let Some((key, by)) = self.stepping.clone() else {
            return false;
        };

        let stepped = self
            .fields(around)
            .iter()
            .find(|field| field.key == key)
            .and_then(|field| field.control.stepped(by));

        self.tried = match stepped {
            Some(Said::Number(value)) => Some((key, value as f64)),
            Some(Said::Fraction(value)) => Some((key, value)),
            _ => return false,
        };
        true
    }

    pub fn let_go(&mut self, around: &Around<'_>) -> Vec<Asked> {
        self.sliding = None;
        self.stepping = None;

        let Some((key, value)) = self.tried.take() else {
            return Vec::new();
        };

        self.fields(around)
            .iter()
            .find(|field| field.key == key && field.control.value() != Some(value))
            .and_then(|field| field.control.at_the_value(value).said())
            .map(|said| changed(&key, said))
            .into_iter()
            .collect()
    }

    fn write_a_number(
        &mut self,
        key: String,
        mut typed: TextField,
        mut is_all_taken: bool,
        event: &KeyEvent,
        around: &Around<'_>,
    ) -> Vec<Asked> {
        let fields = self.fields(around);

        match event.key {
            Key::Escape => return Vec::new(),
            Key::Enter | Key::Tab => return number_written(&key, &typed.text, &fields),

            Key::Up | Key::Down => {
                let by = if event.key == Key::Up { 1.0 } else { -1.0 };
                let control = fields
                    .iter()
                    .find(|field| field.key == key)
                    .map(|field| &field.control);

                let stepped = control.and_then(|control| {
                    let value = control.read(&typed.text).or_else(|| control.value())?;

                    match control.at_the_value(value).stepped(by)? {
                        Said::Number(value) => Some(control.at_the_value(value as f64)),
                        Said::Fraction(value) => Some(control.at_the_value(value)),
                        _ => None,
                    }
                });

                if let Some(stepped) = stepped {
                    typed = TextField::with(&stepped.written());
                    is_all_taken = true;
                }
            }

            _ => {
                let writes =
                    !event.text.is_empty() || matches!(event.key, Key::Backspace | Key::Delete);

                if is_all_taken && writes {
                    typed = TextField::default();
                }

                typed.typed(event);

                if !matches!(event.key, Key::Held(_)) {
                    is_all_taken = false;
                }
            }
        }

        self.doing = Some(Doing::Number {
            key,
            typed,
            is_all_taken,
        });
        Vec::new()
    }

    fn seek_a_font(&mut self, event: &KeyEvent, around: &Around<'_>) -> Vec<Asked> {
        let fields = self.fields(around);
        let place = fields.iter().position(|field| field.key == FAMILY);
        let count = match place.map(|place| &fields[place].control) {
            Some(Control::Pick(families, _)) => families.len(),
            _ => 0,
        };
        let mut asked = Vec::new();

        match event.key {
            Key::Tab => return asked,

            Key::Escape => {
                let is_blank = self.fonts.text.is_empty();

                self.fonts = TextField::default();
                self.families_scrolled = None;

                if is_blank {
                    return asked;
                }
            }

            Key::Enter => {
                if let Some(place) = place {
                    asked = self.press(&fields[place], around);
                }
            }

            Key::Down | Key::Up | Key::PageDown | Key::PageUp => {
                let by = if matches!(event.key, Key::PageDown | Key::PageUp) {
                    A_PAGE
                } else {
                    1
                };

                self.card = if self.focused != place {
                    0
                } else if matches!(event.key, Key::Down | Key::PageDown) {
                    (self.card + by).min(count.saturating_sub(1))
                } else {
                    self.card.saturating_sub(by)
                };
                self.focused = place;
                self.is_among_the_cards = true;
                self.show_the_focused(around);
            }

            _ => {
                if self.fonts.typed(event) {
                    self.show_the_first_font();
                }
            }
        }

        self.doing = Some(Doing::Fonts);
        asked
    }

    fn show_the_first_font(&mut self) {
        self.focused = None;
        self.is_among_the_cards = false;
        self.card = 0;
        self.families_scrolled = Some(0.0);
    }

    pub fn draw(&self, around: &Around<'_>, on: &mut Sketch<'_>) {
        let fields = self.fields(around);
        let page = self.page(&fields, around);
        let style = Style {
            is_slid: self.is_sliding(),
            ..Style::of(on.wear, on.measure)
        };

        Face {
            panel: self,
            fields: &fields,
            page: &page,
            around,
            style,
        }
        .draw(on);

        if let Some(listed) = self.listed(&fields, &page, around) {
            self.draw_the_listed(&listed, around, on);
        }
    }

    fn draw_the_listed(&self, listed: &Listed, around: &Around<'_>, on: &mut Sketch<'_>) {
        let Some(Doing::List { key, typed, at, .. }) = &self.doing else {
            return;
        };
        let wear = *on.wear;
        let fields = self.fields(around);

        let families = matching(around.told.families_for(key), &typed.text);
        let chosen = fields
            .iter()
            .find(|field| field.key == *key)
            .map(|field| field.control.shown())
            .unwrap_or_default();
        let pointed = match self.hover {
            Some(Hit::Listed(row)) => Some(row),
            _ => None,
        };

        draw_the_card(listed.whole, on);
        draw_search(
            listed.search,
            &Words {
                typed,
                unless_typed: "Search fonts",
                count: families.len(),
                has_the_keys: true,
            },
            wear,
            on,
        );
        draw_choices(
            &listed.rows,
            &Choices {
                families: &families,
                chosen: &chosen,
                at: Some(*at),
                pointed,
            },
            wear,
            on,
        );
        self.draw_scrolled(
            "listed",
            listed.rows.within,
            (listed.rows.scrolled, listed.rows.most),
            on,
        );
        on.entered();
    }

    fn listed(&self, fields: &[Field], page: &Page, around: &Around<'_>) -> Option<Listed> {
        let Some(Doing::List {
            key,
            typed,
            at,
            scrolled,
        }) = &self.doing
        else {
            return None;
        };
        let families = around.told.families_for(key);
        let place = fields.iter().position(|field| field.key == *key)?;

        let open = Open {
            place,
            count: matching(families, &typed.text).len(),
            all: families.len(),
            at: *at,
            scrolled: *scrolled,
        };

        Some(Listed::beside(
            page.items[place].control,
            around.room.body,
            &open,
            around.measure,
        ))
    }

    fn draw_scrolled(
        &self,
        who: &str,
        view: Rect,
        (scrolled, most): (f32, f32),
        on: &mut Sketch<'_>,
    ) {
        if most <= 0.0 {
            return;
        }

        let width = on.of(4.0);
        let height = (view.height * view.height / (view.height + most)).max(on.of(24.0));
        let top = view.y + (view.height - height) * scrolled / most;

        on.moving(Moving::Gliding {
            who: Glider::Of(named(("scrolled", who))),
            along: Along::Down,
            rect: Rect::new(
                view.right() - width - on.of(2.0),
                top.round(),
                width,
                height.round(),
            ),
            tint: Tint::solid(mixed(on.wear.ground, on.wear.text, 0.3)),
            radius: width / 2.0,
            is_held: self.is_scrolled_by_hand,
        });
    }

    fn show_the_listed(&mut self, around: &Around<'_>) {
        let fields = self.fields(around);
        let page = self.page(&fields, around);

        let Some(listed) = self.listed(&fields, &page, around) else {
            return;
        };

        if let Some(Doing::List { at, scrolled, .. }) = &mut self.doing {
            *scrolled = Some(listed.rows.scrolled_to(*at));
        }
    }

    fn show_the_focused(&mut self, around: &Around<'_>) {
        let fields = self.fields(around);
        let page = self.page(&fields, around);
        let margin = around.measure.of(40.0).min(page.view.height / 4.0);

        self.scrolled = page.scrolled;

        let Some(item) = self.focused.and_then(|place| page.items.get(place)) else {
            return;
        };

        if let Some(families) = page
            .families
            .filter(|families| self.focused == Some(families.place))
        {
            self.families_scrolled = Some(families.scrolled_to(self.card));
        }

        let shown = if self.is_among_the_cards && item.cards.count > 0 {
            item.cards.rect(self.card)
        } else {
            item.row
        };
        let margin = margin.min((page.view.height - shown.height).max(0.0) / 2.0);

        let above = page.view.y + margin - shown.y;
        let below = shown.bottom() + margin - page.view.bottom();

        let by = if above > 0.0 { -above } else { below.max(0.0) };

        self.scrolled = (page.scrolled + by).clamp(0.0, page.most);
    }
}

fn hit_in(
    place: usize,
    field: &Field,
    control: Rect,
    (x, y): (f32, f32),
    measure: &Measure,
) -> Hit {
    let parts = options_in(field, control);

    if !parts.is_empty() {
        return parts
            .iter()
            .position(|part| part.holds(x, y))
            .map_or(Hit::Row(place), |option| Hit::Option(place, option));
    }

    match &field.control {
        Control::Number { is_slid: true, .. } => {
            let track = track_of(control, measure);

            if x > track.right() + measure.of(10.0) {
                Hit::Value(place)
            } else {
                Hit::Slider(place)
            }
        }

        Control::Number { .. } => {
            let (less, more) = steps(control);

            if less.holds(x, y) {
                Hit::Less(place)
            } else if more.holds(x, y) {
                Hit::More(place)
            } else {
                Hit::Value(place)
            }
        }

        _ => Hit::Control(place),
    }
}

fn option_chosen(field: &Field, option: usize) -> Option<Asked> {
    let Control::Choice(options, chosen) = &field.control else {
        return None;
    };

    let (_, said) = options.get(option).filter(|_| option != *chosen)?;

    Some(changed(&field.key, said.clone()))
}

fn changed(key: &str, said: Said) -> Asked {
    Asked::Change(Change::of(key, said))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Knob {
    pub label: &'static str,
    pub section: &'static str,
    pub shown: String,
    pub turned: Option<Change>,
}

pub fn knobs(told: &Told<'_>) -> Vec<Knob> {
    Section::ALL
        .into_iter()
        .filter(|section| *section != Section::Keys)
        .flat_map(|section| fields::of(section, told))
        .map(|field| Knob {
            label: field.label,
            section: field.section.name(),
            shown: match &field.control {
                Control::Themes(_) => told.config.theme.named(told.is_dark).to_owned(),
                Control::Switch { is_on, .. } => if *is_on { "on" } else { "off" }.to_owned(),
                control => control.shown(),
            },
            turned: match field.control {
                Control::Switch { turned, .. } => Some(Change::of(&field.key, turned)),
                _ => None,
            },
        })
        .collect()
}

pub fn wearing(name: &str, told: &Told<'_>) -> Option<Change> {
    let place = told.themes.iter().position(|(known, _)| known == name)?;

    match worn(place, told)? {
        Asked::Change(change) => Some(change),
        Asked::CopyTheme(_) | Asked::Leave => None,
    }
}

fn worn(place: usize, told: &Told<'_>) -> Option<Asked> {
    let (name, theme) = told.themes.get(place)?;

    let said = match &told.config.theme {
        Themes::ByTheDesktop { light, .. } if is_of(theme, true) => Said::Themes {
            dark: name.clone(),
            light: light.clone(),
        },
        Themes::ByTheDesktop { dark, .. } => Said::Themes {
            dark: dark.clone(),
            light: name.clone(),
        },
        Themes::One(_) => Said::Text(name.clone()),
    };

    Some(changed("theme", said))
}

fn text_change(key: &str, text: &str) -> Change {
    let text = text.trim();

    Change::of(
        key,
        if text.is_empty() {
            Said::AsMade
        } else {
            Said::Text(text.to_owned())
        },
    )
}

fn matching<'a>(families: &'a [String], typed: &str) -> Vec<&'a String> {
    let typed = typed.to_lowercase();

    families
        .iter()
        .filter(|family| family.to_lowercase().contains(&typed))
        .collect()
}

fn number_written(key: &str, written: &str, fields: &[Field]) -> Vec<Asked> {
    fields
        .iter()
        .find(|field| field.key == key)
        .and_then(|field| {
            let value = field.control.read(written)?;

            (field.control.value() != Some(value))
                .then(|| field.control.at_the_value(value).said())?
        })
        .map(|said| changed(key, said))
        .into_iter()
        .collect()
}

#[cfg(test)]
mod tests;
