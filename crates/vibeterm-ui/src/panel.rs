mod aloud;
mod controls;
mod face;
mod fields;
mod items;
mod list;
mod page;
mod specimen;

use std::borrow::Cow;

use controls::{Style, copy_in, options_in, steps, track_of, worn_when};
use face::Face;
use fields::{Control, Field, KIND, is_of};
pub use items::icon_of_an_item;
use items::{Preview, Sample};
use list::{Choices, Listed, Open, Sought as Words, draw_choices, draw_search, draw_the_card};
use page::{Asked as Sought, Page};
use vibeterm_config::{Change, Chord, Config, MenuItem, Said, Themes};
use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};
use vibeterm_theme::Theme;

use crate::{Lettered, Measure, Rect, Room, Sketch, TextField};

const A_PAGE: usize = 9;

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Section {
    #[default]
    Appearance,
    Text,
    Mouse,
    Scrolling,
    Shell,
    Window,
    Keys,
}

impl Section {
    pub const ALL: [Self; 7] = [
        Self::Appearance,
        Self::Text,
        Self::Mouse,
        Self::Scrolling,
        Self::Shell,
        Self::Window,
        Self::Keys,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Text => "Text and cursor",
            Self::Mouse => "Mouse and clipboard",
            Self::Scrolling => "Scrolling",
            Self::Shell => "Shell",
            Self::Window => "Windows",
            Self::Keys => "Keys",
        }
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
enum Shown {
    Section(Section),
    Changed,
    Found,
}

impl Shown {
    const fn section(self) -> Option<Section> {
        match self {
            Self::Section(section) => Some(section),
            Self::Changed | Self::Found => None,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Section(section) => section.name(),
            Self::Changed => "Changed",
            Self::Found => "Found",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Change(Change),
    CopyTheme(String),
    EditTheFile,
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
    Group(usize),
    Changed,
    Heading(usize),
    Sample(Sample),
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
    group: Option<usize>,
    is_on_the_changed: bool,
    kind: usize,
    sample: Sample,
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

    fn shown(&self) -> Shown {
        if self.is_seeking() {
            Shown::Found
        } else if self.is_on_the_changed {
            Shown::Changed
        } else {
            Shown::Section(self.section)
        }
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

        let shown = self.shown();

        let mut listed = match shown {
            Shown::Section(section) => fields::of(section, told),
            Shown::Changed => fields::changed(told),
            Shown::Found => fields::all(told),
        };

        match shown {
            Shown::Section(Section::Appearance) => {
                let place = listed
                    .iter()
                    .position(|field| matches!(field.control, Control::Themes(_)));

                listed.insert(place.unwrap_or(0), fields::kinds_of_themes(self.kind));
            }

            Shown::Changed => listed.push(fields::the_file(!listed.is_empty())),

            Shown::Section(_) | Shown::Found => {
                listed.sort_by_key(|field| field.key == FAMILY);
            }
        }

        let fonts = shown.section().map_or("", |_| self.fonts.text.trim());
        let is_shown = |theme: &usize| {
            let (name, theme) = &told.themes[*theme];

            match shown {
                Shown::Section(_) => self.kind == 0 || is_of(theme, self.kind == 1),
                Shown::Changed => worn_when(name, told).is_some(),
                Shown::Found => true,
            }
        };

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

                (_, Control::Themes(names)) => Field {
                    control: Control::Themes(names.into_iter().filter(is_shown).collect()),
                    ..field
                },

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
                shown: self.shown(),
                group: self.group,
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

        self.group = None;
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

        if is_a_chord && !self.is_edited_by(event) {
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

            Key::Left | Key::Right if !self.is_edited_by(event) => {
                let by = if event.key == Key::Left { -1.0 } else { 1.0 };

                match focused {
                    Some(field) => self.turn(field, by),
                    None => Vec::new(),
                }
            }

            Key::Delete if focused.is_some_and(|field| field.is_said) && held.is_empty() => focused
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

                if self.seek.is_changed_by(event) {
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

    fn is_edited_by(&self, event: &KeyEvent) -> bool {
        if self.seek.text.is_empty() {
            return false;
        }

        match event.modifiers.without_locks() {
            Modifiers::NONE => self.focused.is_none(),

            Modifiers::CONTROL => matches!(
                event.key,
                Key::Backspace
                    | Key::Delete
                    | Key::Left
                    | Key::Right
                    | Key::Home
                    | Key::End
                    | Key::Letter('a')
            ),

            _ => self.seek.is_selected_in_by(event),
        }
    }

    pub fn typed_in(&self) -> &TextField {
        match &self.doing {
            Some(
                Doing::Text { field, .. }
                | Doing::List { typed: field, .. }
                | Doing::Number { typed: field, .. },
            ) => field,

            Some(Doing::Fonts) => &self.fonts,
            Some(Doing::Chord { .. }) | None => &self.seek,
        }
    }

    pub const fn is_seeking_alone(&self) -> bool {
        self.doing.is_none()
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
        self.group = None;
    }

    fn go_to_the_next(&mut self, is_back: bool) {
        let last = Section::ALL.len();

        let place = if self.is_on_the_changed {
            last
        } else {
            Section::ALL
                .iter()
                .position(|section| *section == self.section)
                .unwrap_or(0)
        };
        let step = if is_back { last } else { 1 };

        match Section::ALL.get((place + step) % (last + 1)) {
            Some(section) => self.go_to(*section),
            None => self.go_to_the_changed(),
        }
    }

    fn go_to_the_changed(&mut self) {
        self.go_to(self.section);
        self.is_on_the_changed = true;
    }

    fn go_to_the_group(&mut self, section: Section, group: usize, around: &Around<'_>) {
        self.go_to(section);

        let page = self.page(&self.fields(around), around);

        if let Some(heading) = page.headings.get(group) {
            self.scrolled = (heading.rect.y - page.view.y).clamp(0.0, page.most);
        }

        self.group = Some(group);
    }

    fn go_to(&mut self, section: Section) {
        self.seek_nothing();
        self.card = 0;
        self.fonts = TextField::default();
        self.families_scrolled = None;
        self.is_on_the_changed = false;
        self.section = section;
    }

    pub fn lead_to(&mut self, key: &str, around: &Around<'_>) {
        let all = fields::all(&around.told);
        let Some(section) = place_of_the_setting(&all, key).map(|place| all[place].section) else {
            return;
        };

        self.doing = None;
        self.hover = None;
        self.go_to(section);

        let fields = self.fields(around);
        let Some(place) = place_of_the_setting(&fields, key) else {
            return;
        };
        let page = self.page(&fields, around);

        self.enter(place, true, &fields, &page);
        self.is_led_by_keys = true;
        self.is_scrolled_by_hand = false;
        self.show_the_focused(around);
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

        let has_a_head = matches!(fields[place].control, Control::Items(_));

        if has_a_head && is_down != self.is_among_the_cards && (is_down || self.card == 0) {
            self.is_among_the_cards = is_down;
            self.card = 0;
            return true;
        }

        let is_searched = |place: usize| page.search.is_some() && fields[place].key == FAMILY;

        if !is_down && is_searched(place) && self.card == 0 {
            self.doing = Some(Doing::Fonts);
            return false;
        }

        if cards.count > 0 && (!has_a_head || self.is_among_the_cards) {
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

            if is_searched(place + 1) {
                self.doing = Some(Doing::Fonts);
                return false;
            }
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

        let is_at_its_head = is_from_above && matches!(fields[place].control, Control::Items(_));

        self.focused = Some(place);
        self.is_among_the_cards = cards.count > 0 && !is_at_its_head;
        self.card = match worn {
            Some(worn) => worn,
            None if is_from_above => 0,
            None => cards.count.saturating_sub(1),
        };
    }

    fn turn(&mut self, field: &Field, by: f64) -> Vec<Asked> {
        let listed = match &field.control {
            Control::Themes(names) => Some(names.len()),
            Control::Pick(families, _) if field.is_listed_in(self.shown()) => Some(families.len()),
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

        if let Control::Items(_) = field.control {
            if self.is_among_the_cards {
                return Vec::new();
            }

            return self
                .chosen_from(field, usize::from(by > 0.0))
                .into_iter()
                .collect();
        }

        if let Control::Choice(options, chosen) = &field.control {
            let next = if by > 0.0 {
                (chosen + 1).min(options.len() - 1)
            } else {
                chosen.saturating_sub(1)
            };

            return self.chosen_from(field, next).into_iter().collect();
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

                return self.chosen_from(field, next).into_iter().collect();
            }

            Control::Items(_) if self.is_among_the_cards => {
                return field
                    .control
                    .turned_at(self.card)
                    .map(|said| changed(&key, said))
                    .into_iter()
                    .collect();
            }

            Control::Items(_) => {
                let next = usize::from(field.control.chosen() == Some(0));

                return self.chosen_from(field, next).into_iter().collect();
            }

            Control::Button(_) => return vec![Asked::EditTheFile],
            Control::Remove => return vec![changed(&key, Said::AsMade)],

            Control::Text(text, _) => Some(Doing::Text {
                key,
                field: TextField::with(text),
            }),

            Control::Chords(_) => Some(Doing::Chord { key }),

            Control::Pick(options, _) if field.is_listed_in(self.shown()) => {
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

        self.show_the_listed(around);
        Vec::new()
    }

    fn chosen_from(&mut self, field: &Field, option: usize) -> Option<Asked> {
        if field.key == KIND {
            if option != self.kind {
                self.card = 0;
            }

            self.kind = option;
            return None;
        }

        field
            .control
            .said_by(option)
            .map(|said| changed(&field.key, said))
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
                mut scrolled,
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
                        if typed.is_changed_by(event) {
                            at = 0;
                            scrolled = None;
                        }
                    }
                }

                self.doing = Some(Doing::List {
                    key,
                    typed,
                    at,
                    scrolled,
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

        if page.nav.seek.holds(x, y) {
            return Some(Hit::Seek);
        }

        if page.nav.changed.holds(x, y) {
            return Some(Hit::Changed);
        }

        if let Some(group) = page
            .nav
            .groups
            .iter()
            .position(|(_, rect)| rect.holds(x, y))
        {
            return Some(Hit::Group(group));
        }

        if let Some((section, _)) = page.nav.sections.iter().find(|(_, rect)| rect.holds(x, y)) {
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

        if let Some(heading) = page
            .headings
            .iter()
            .position(|heading| heading.leads_to.is_some() && heading.rect.holds(x, y))
        {
            return Some(Hit::Heading(heading));
        }

        let sample = fields
            .iter()
            .zip(&page.items)
            .find_map(|(field, item)| self.preview(field, item, page, measure))
            .and_then(|preview| {
                preview
                    .chips
                    .into_iter()
                    .find(|(_, rect)| rect.holds(x, y))
                    .map(|(sample, _)| Hit::Sample(sample))
            });

        if sample.is_some() {
            return sample;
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
                    let is_a_theme = matches!(field.control, Control::Themes(_));

                    return Some(if is_a_theme && copy_in(rect, measure).holds(x, y) {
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

    fn preview(
        &self,
        field: &Field,
        item: &page::Item,
        page: &Page,
        measure: &Measure,
    ) -> Option<Preview> {
        match &field.control {
            Control::Items(items) => Preview::beside(item, items, self.sample, page, measure),
            _ => None,
        }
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

        if let Some(field) = field
            && let Some(section) = self.shown().section()
        {
            self.group = group_of(section, field);
        }

        match (hit, field) {
            (Hit::Nav(section), _) => self.go_to(section),
            (Hit::Group(group), _) => self.go_to_the_group(self.section, group, around),
            (Hit::Changed, _) => self.go_to_the_changed(),
            (Hit::Sample(sample), _) => self.sample = sample,

            (Hit::Heading(heading), _) => {
                if let Some((section, group)) = page.headings[heading].leads_to {
                    self.go_to_the_group(section, group, around);
                }
            }

            (Hit::Seek, _) => {
                self.focused = None;
                self.is_among_the_cards = false;
            }

            (Hit::Undo(_), Some(field)) => asked.push(changed(&field.key, Said::AsMade)),

            (Hit::Option(_, option), Some(field)) => {
                asked.extend(self.chosen_from(field, option));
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

                match &field.control {
                    Control::Items(items) => {
                        self.show_the_item(items);
                        asked.extend(self.press(field, around));
                    }

                    Control::Themes(names) => {
                        asked.extend(names.get(card).and_then(|name| worn(*name, &around.told)));
                    }

                    _ => {}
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

    fn show_the_item(&mut self, items: &[(MenuItem, bool)]) {
        self.sample = items
            .get(self.card)
            .and_then(|(item, _)| Sample::showing(item.when()))
            .unwrap_or(self.sample);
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

            Key::Up | Key::PageUp if self.focused != place || self.card == 0 => {
                self.leave_the_fonts_upward(place, &fields, around);
                return asked;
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
                if self.fonts.is_changed_by(event) {
                    self.show_the_first_font();
                }
            }
        }

        self.doing = Some(Doing::Fonts);
        asked
    }

    fn leave_the_fonts_upward(
        &mut self,
        place: Option<usize>,
        fields: &[Field],
        around: &Around<'_>,
    ) {
        let page = self.page(fields, around);

        match place.and_then(|place| place.checked_sub(1)) {
            Some(before) => self.enter(before, false, fields, &page),

            None => {
                self.focused = None;
                self.is_among_the_cards = false;
            }
        }

        self.is_led_by_keys = true;
        self.show_the_focused(around);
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
        on.scrolled(
            "listed",
            listed.rows.within,
            (listed.rows.scrolled, listed.rows.most),
            self.is_scrolled_by_hand,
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

        let field = self.focused.and_then(|place| fields.get(place));

        if let Some(field) = field
            && let Some(section) = self.shown().section()
        {
            self.group = group_of(section, field);
        }

        if self.is_among_the_cards
            && let Some(Control::Items(items)) = field.map(|field| &field.control)
        {
            self.show_the_item(items);
        }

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

fn place_of_the_setting(fields: &[Field], key: &str) -> Option<usize> {
    let is_it = |field: &&Field| field.key == key;
    let is_set_there = |field: &Field| !matches!(field.control, Control::Switch { .. });

    fields
        .iter()
        .position(|field| is_it(&field) && is_set_there(field))
        .or_else(|| fields.iter().position(|field| is_it(&field)))
}

fn group_of(section: Section, field: &Field) -> Option<usize> {
    fields::groups_of(section)
        .iter()
        .position(|group| *group == field.group)
}

fn hit_in(
    place: usize,
    field: &Field,
    control: Rect,
    (x, y): (f32, f32),
    measure: &Measure,
) -> Hit {
    let parts = options_in(&field.control, control);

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

fn changed(key: &str, said: Said) -> Asked {
    Asked::Change(Change::of(key, said))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Knob {
    pub key: String,
    pub label: Cow<'static, str>,
    pub section: &'static str,
    pub shown: String,
    pub turned: Option<Change>,
}

pub fn knobs(told: &Told<'_>) -> Vec<Knob> {
    Section::ALL
        .into_iter()
        .filter(|section| *section != Section::Keys)
        .flat_map(|section| fields::of(section, told))
        .filter(|field| !matches!(field.control, Control::Button(_) | Control::Remove))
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
            key: field.key,
        })
        .collect()
}

pub fn wearing(name: &str, told: &Told<'_>) -> Option<Change> {
    let place = told.themes.iter().position(|(known, _)| known == name)?;

    match worn(place, told)? {
        Asked::Change(change) => Some(change),
        Asked::CopyTheme(_) | Asked::EditTheFile | Asked::Leave => None,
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
