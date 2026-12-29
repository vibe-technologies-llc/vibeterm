use vibeterm_config::{Action, Change, Chord, Config, CursorShape, Said, Themes};
use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};
use vibeterm_theme::{Appearance, Theme};

use crate::{Icon, Measure, Rect, Sketch, TextField, Wear, overlay::draw_field};

const SECTIONS_WIDTH: f32 = 168.0;
const WIDEST: f32 = 760.0;
const PADDING: f32 = 24.0;
const ROW: f32 = 58.0;
const CONTROL: f32 = 30.0;
const CARD_WIDTH: f32 = 216.0;
const CARD_HEIGHT: f32 = 132.0;
const NARROW: f32 = 620.0;
const LISTED: usize = 9;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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

    const fn name(self) -> &'static str {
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

#[derive(Clone, Copy, Debug)]
pub struct Told<'a> {
    pub config: &'a Config,
    pub themes: &'a [(String, Theme)],
    pub families: &'a [String],
    pub is_dark: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Control {
    Switch(bool),
    Choice(Vec<(&'static str, Said)>, usize),
    Number {
        value: f64,
        least: f64,
        most: f64,
        step: f64,
        shown: String,
        is_whole: bool,
    },
    Pick(Vec<String>, String),
    Text(String, &'static str),
    Chords(Vec<Chord>),
    Themes(Slot),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Only,
    Dark,
    Light,
}

#[derive(Clone, Debug, PartialEq)]
struct Field {
    key: String,
    label: String,
    about: &'static str,
    control: Control,
    is_said: bool,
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
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel {
    section: Section,
    focused: usize,
    card: usize,
    scrolled: f32,
    doing: Option<Doing>,
}

struct Placed {
    row: Rect,
    control: Rect,
    undo: Rect,
}

impl Panel {
    pub fn section(&self) -> Section {
        self.section
    }

    pub fn is_typing(&self) -> bool {
        self.doing.is_some()
    }

    pub fn go_to(&mut self, section: Section) {
        *self = Self {
            section,
            ..Self::default()
        };
    }

    pub fn scroll(&mut self, by: f32, within: Rect, told: &Told<'_>, measure: &Measure) {
        self.scrolled = (self.scrolled + by).clamp(0.0, self.most(within, told, measure));
    }

    pub fn typed(
        &mut self,
        event: &KeyEvent,
        within: Rect,
        told: &Told<'_>,
        measure: &Measure,
    ) -> Vec<Asked> {
        if event.stroke == Stroke::Release {
            return Vec::new();
        }

        if let Some(doing) = self.doing.take() {
            return self.go_on(doing, event, told);
        }

        let fields = fields(self.section, told);
        let count = fields.len();
        let shift = event.modifiers.has(Modifiers::SHIFT);
        let asked = match event.key {
            Key::Escape => vec![Asked::Leave],

            Key::Tab if shift => {
                self.focused = (self.focused + count - 1) % count;
                Vec::new()
            }

            Key::Tab => {
                self.focused = (self.focused + 1) % count;
                Vec::new()
            }

            Key::PageDown | Key::PageUp => {
                let sections = Section::ALL;
                let step = if event.key == Key::PageDown {
                    1
                } else {
                    sections.len() - 1
                };
                let place = sections
                    .iter()
                    .position(|section| *section == self.section)
                    .unwrap_or(0);

                self.go_to(sections[(place + step) % sections.len()]);
                return Vec::new();
            }

            key => match fields.get(self.focused) {
                Some(field) => self.typed_on(field, key, within, told, measure),
                None => Vec::new(),
            },
        };

        self.show_the_focused(within, told, measure);
        asked
    }

    fn typed_on(
        &mut self,
        field: &Field,
        key: Key,
        within: Rect,
        told: &Told<'_>,
        measure: &Measure,
    ) -> Vec<Asked> {
        let change = |said: Said| vec![Asked::Change(Change::of(&field.key, said))];

        if let Control::Themes(slot) = field.control {
            let count = told.themes.len();
            let across = cards_across(self.content(within, measure).width, measure);

            match key {
                Key::Right => self.card = (self.card + 1).min(count.saturating_sub(1)),
                Key::Left => self.card = self.card.saturating_sub(1),
                Key::Down if self.card + across < count => self.card += across,
                Key::Up if self.card >= across => self.card -= across,
                Key::Down => self.focused += 1,
                Key::Up => self.focused = self.focused.saturating_sub(1),
                Key::Letter('c') => {
                    return told
                        .themes
                        .get(self.card)
                        .map(|(name, _)| Asked::CopyTheme(name.clone()))
                        .into_iter()
                        .collect();
                }
                Key::Enter | Key::Letter(' ') => {
                    return self
                        .theme_chosen(self.card, slot, told)
                        .into_iter()
                        .collect();
                }
                _ => {}
            }

            self.focused = self.focused.min(fields_count(self.section, told) - 1);
            return Vec::new();
        }

        match key {
            Key::Up => self.focused = self.focused.saturating_sub(1),

            Key::Down => {
                self.focused = (self.focused + 1).min(fields_count(self.section, told) - 1);
            }

            Key::Backspace | Key::Delete if field.is_said => return change(Said::AsMade),
            Key::Left => return stepped(field, -1.0).map(change).unwrap_or_default(),
            Key::Right => return stepped(field, 1.0).map(change).unwrap_or_default(),
            Key::Enter | Key::Letter(' ') => return self.pressed_on(field, told),
            _ => {}
        }

        Vec::new()
    }

    fn pressed_on(&mut self, field: &Field, told: &Told<'_>) -> Vec<Asked> {
        let key = field.key.clone();

        self.doing = match &field.control {
            Control::Switch(on) => {
                return vec![Asked::Change(Change::of(&key, Said::Yes(!on)))];
            }

            Control::Choice(options, chosen) => {
                let next = (chosen + 1) % options.len();

                return vec![Asked::Change(Change::of(&key, options[next].1.clone()))];
            }

            Control::Text(text, _) => Some(Doing::Text {
                key,
                field: TextField::with(text),
            }),

            Control::Chords(_) => Some(Doing::Chord { key }),

            Control::Pick(options, chosen) => Some(Doing::List {
                key,
                typed: TextField::default(),
                at: options
                    .iter()
                    .position(|option| option == chosen)
                    .unwrap_or(0),
            }),

            Control::Themes(slot) => {
                return self
                    .theme_chosen(self.card, *slot, told)
                    .into_iter()
                    .collect();
            }

            Control::Number { .. } => None,
        };

        Vec::new()
    }

    fn go_on(&mut self, doing: Doing, event: &KeyEvent, told: &Told<'_>) -> Vec<Asked> {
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
                        vec![Asked::Change(Change::of(&key, Said::Several(Vec::new())))]
                    }

                    pressed => {
                        let chord = Chord::new(held, pressed).to_string();

                        if chord.parse::<Chord>().is_err() {
                            return Vec::new();
                        }

                        vec![Asked::Change(Change::of(&key, Said::Text(chord)))]
                    }
                }
            }

            Doing::List {
                key,
                mut typed,
                mut at,
            } => {
                let options = matching(told.families, &typed.text);

                match event.key {
                    Key::Escape => return Vec::new(),

                    Key::Enter => {
                        return options
                            .get(at)
                            .map(|family| {
                                Asked::Change(Change::of(&key, Said::Text((*family).clone())))
                            })
                            .into_iter()
                            .collect();
                    }

                    Key::Down | Key::Tab => at = (at + 1).min(options.len().saturating_sub(1)),
                    Key::Up => at = at.saturating_sub(1),
                    Key::PageDown => at = (at + LISTED).min(options.len().saturating_sub(1)),
                    Key::PageUp => at = at.saturating_sub(LISTED),

                    _ => {
                        if typed.typed(event) {
                            at = 0;
                        }
                    }
                }

                self.doing = Some(Doing::List { key, typed, at });
                Vec::new()
            }
        }
    }

    pub fn take_text(&mut self, text: &str) {
        if let Some(Doing::Text { field, .. } | Doing::List { typed: field, .. }) = &mut self.doing
        {
            field.insert(text);
        }
    }

    pub fn pressed(
        &mut self,
        x: f32,
        y: f32,
        within: Rect,
        told: &Told<'_>,
        measure: &Measure,
    ) -> Vec<Asked> {
        if let Some(section) = self.section_at(x, y, within, measure) {
            self.go_to(section);
            return Vec::new();
        }

        let fields = fields(self.section, told);
        let placed = self.placed(&fields, within, told, measure);

        if let Some(Doing::List { key, typed, at }) = self.doing.take() {
            let options = matching(told.families, &typed.text);
            let list = self
                .place_of(&key, &fields)
                .map(|place| list_rect(placed[place].control, within, measure));

            if let Some((list, row)) = list.filter(|(list, _)| list.holds(x, y)) {
                let first = first_listed(at);
                let line = ((y - list.y) / row) as usize;

                return line
                    .checked_sub(1)
                    .and_then(|line| options.get(first + line))
                    .map(|family| Asked::Change(Change::of(&key, Said::Text((*family).clone()))))
                    .into_iter()
                    .collect();
            }

            return Vec::new();
        }

        let left_text = match self.doing.take() {
            Some(Doing::Text { key, field }) => vec![Asked::Change(text_change(&key, &field.text))],
            _ => Vec::new(),
        };

        let content = self.content(within, measure);

        let Some((place, at)) = placed
            .iter()
            .enumerate()
            .find(|(_, at)| content.holds(x, y) && at.row.holds(x, y))
        else {
            return left_text;
        };

        self.focused = place;

        let field = &fields[place];

        if field.is_said && at.undo.holds(x, y) {
            return vec![Asked::Change(Change::of(&field.key, Said::AsMade))];
        }

        if let Control::Themes(slot) = field.control {
            return self.pressed_on_themes(x, y, at.row, slot, told, measure);
        }

        if !at.control.holds(x, y) {
            return left_text;
        }

        let change = |said: Said| vec![Asked::Change(Change::of(&field.key, said))];

        match &field.control {
            Control::Choice(options, _) => choices(at.control, options, measure)
                .into_iter()
                .zip(options)
                .find(|(rect, _)| rect.holds(x, y))
                .map(|(_, (_, said))| change(said.clone()))
                .unwrap_or_default(),

            Control::Number { .. } => {
                let (less, more) = steps(at.control);
                let by = if less.holds(x, y) {
                    -1.0
                } else if more.holds(x, y) {
                    1.0
                } else {
                    return Vec::new();
                };

                stepped(field, by).map(change).unwrap_or_default()
            }

            _ => self.pressed_on(field, told),
        }
    }

    fn pressed_on_themes(
        &mut self,
        x: f32,
        y: f32,
        row: Rect,
        slot: Slot,
        told: &Told<'_>,
        measure: &Measure,
    ) -> Vec<Asked> {
        let Some((place, card)) = cards(row, told.themes.len(), measure)
            .into_iter()
            .enumerate()
            .find(|(_, card)| card.holds(x, y))
        else {
            return Vec::new();
        };

        self.card = place;

        if copy_button(card, measure).holds(x, y) {
            return vec![Asked::CopyTheme(told.themes[place].0.clone())];
        }

        self.theme_chosen(place, slot, told).into_iter().collect()
    }

    fn theme_chosen(&self, place: usize, slot: Slot, told: &Told<'_>) -> Option<Asked> {
        let (name, _) = told.themes.get(place)?;
        let said = match (&told.config.theme, slot) {
            (Themes::ByTheDesktop { light, .. }, Slot::Dark) => Said::Themes {
                dark: name.clone(),
                light: light.clone(),
            },
            (Themes::ByTheDesktop { dark, .. }, Slot::Light) => Said::Themes {
                dark: dark.clone(),
                light: name.clone(),
            },
            _ => Said::Text(name.clone()),
        };

        Some(Asked::Change(Change::of("theme", said)))
    }

    pub fn is_over_a_control(
        &self,
        x: f32,
        y: f32,
        within: Rect,
        told: &Told<'_>,
        measure: &Measure,
    ) -> bool {
        let fields = fields(self.section, told);

        self.section_at(x, y, within, measure).is_some()
            || self
                .placed(&fields, within, told, measure)
                .iter()
                .zip(&fields)
                .any(|(at, field)| at.control.holds(x, y) || field.is_said && at.undo.holds(x, y))
    }

    pub fn draw(&self, within: Rect, told: &Told<'_>, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let content = self.content(within, on.measure);
        let fields = fields(self.section, told);
        let placed = self.placed(&fields, within, told, on.measure);

        on.fill(within, wear.ground, 0.0);

        for (section, rect) in sections(within, on.measure) {
            let is_shown = section == self.section;
            let behind = if is_shown { wear.raised } else { wear.ground };

            if is_shown {
                on.fill(rect, behind, on.of(8.0));
            }

            let colour = if is_shown { wear.text } else { wear.faint };
            let aside = on.of(12.0);

            on.text_within(
                Rect::new(rect.x + aside, rect.y, rect.width - aside, rect.height),
                section.name(),
                colour,
                behind,
            );
        }

        on.clip_to(Some(content));

        for (place, (field, at)) in fields.iter().zip(&placed).enumerate() {
            let is_focused = place == self.focused;

            self.draw_field(field, at, is_focused, told, on);
        }

        on.clip_to(None);

        if let Some(Doing::List { key, typed, at }) = &self.doing
            && let Some(place) = self.place_of(key, &fields)
        {
            draw_list(placed[place].control, within, told.families, typed, *at, on);
        }

        let most = self.most(within, told, on.measure);

        if most > 0.0 {
            draw_scrollbar(content, self.scrolled, most, on);
        }
    }

    fn draw_field(
        &self,
        field: &Field,
        at: &Placed,
        is_focused: bool,
        told: &Told<'_>,
        on: &mut Sketch<'_>,
    ) {
        let wear = *on.wear;
        let letter = on.measure.letter_height;
        let room = (at.undo.x - at.row.x - on.of(8.0)).max(0.0);
        let ring = on.of(2.0).max(1.0);

        if let Control::Themes(slot) = field.control {
            on.heading(at.row.x, at.row.y, &field.label, wear.text, wear.ground);

            let told_width = on.measure.width_of(field.about);

            on.text(
                at.row.right() - told_width,
                at.row.y,
                field.about,
                wear.faint,
                wear.ground,
            );

            let chosen = match slot {
                Slot::Only => told.config.theme.named(told.is_dark),
                Slot::Dark => told.config.theme.named(true),
                Slot::Light => told.config.theme.named(false),
            };

            for (place, card) in cards(at.row, told.themes.len(), on.measure)
                .into_iter()
                .enumerate()
            {
                let (name, theme) = &told.themes[place];

                draw_card(
                    card,
                    name,
                    theme,
                    name == chosen,
                    is_focused && place == self.card,
                    on,
                );
            }

            return;
        }

        let text_height = letter * 2.0 + on.of(2.0);
        let top = at.row.y + (at.row.height - text_height) / 2.0;

        on.text(
            at.row.x,
            top,
            &on.measure.fitted(&field.label, room),
            wear.text,
            wear.ground,
        );
        on.text(
            at.row.x,
            top + letter + on.of(2.0),
            &on.measure.fitted(field.about, room),
            wear.faint,
            wear.ground,
        );

        if field.is_said {
            let icon = on.of(14.0);

            on.icon(
                at.undo.centered(icon, icon),
                Icon::Undo,
                wear.faint,
                wear.ground,
            );
        }

        self.draw_control(field, at.control, on);

        if is_focused {
            on.border(
                at.control.inset(-on.of(3.0)),
                wear.accent,
                on.of(11.0),
                ring,
            );
        }
    }

    fn draw_control(&self, field: &Field, rect: Rect, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let radius = on.of(8.0);
        let aside = on.of(10.0);
        let inner = Rect::new(
            rect.x + aside,
            rect.y,
            (rect.width - 2.0 * aside).max(0.0),
            rect.height,
        );

        match &field.control {
            Control::Switch(is_on) => {
                let track = if *is_on { wear.accent } else { wear.lifted };
                let knob = if *is_on { wear.on_accent } else { wear.text };
                let gap = on.of(4.0);
                let side = rect.height - 2.0 * gap;
                let left = if *is_on {
                    rect.right() - gap - side
                } else {
                    rect.x + gap
                };

                on.fill(rect, track, rect.height / 2.0);
                on.fill(Rect::new(left, rect.y + gap, side, side), knob, side / 2.0);
            }

            Control::Choice(options, chosen) => {
                on.fill(rect, wear.raised, radius);

                for (place, (part, (name, _))) in choices(rect, options, on.measure)
                    .into_iter()
                    .zip(options)
                    .enumerate()
                {
                    let is_chosen = place == *chosen;
                    let behind = if is_chosen { wear.accent } else { wear.raised };
                    let colour = if is_chosen {
                        wear.on_accent
                    } else {
                        wear.faint
                    };

                    if is_chosen {
                        on.fill(part.inset(on.of(2.0)), behind, on.of(6.0));
                    }

                    on.text_centered(part, name, colour, behind);
                }
            }

            Control::Number {
                value,
                least,
                most,
                shown,
                ..
            } => {
                let (less, more) = steps(rect);
                let icon = on.of(12.0);
                let share = ((value - least) / (most - least)).clamp(0.0, 1.0) as f32;
                let line = on.of(2.0).max(1.0);
                let middle = Rect::new(
                    less.right(),
                    rect.bottom() - line - on.of(4.0),
                    more.x - less.right(),
                    line,
                );

                on.fill(rect, wear.raised, radius);
                on.icon(
                    less.centered(icon, icon),
                    Icon::Minus,
                    wear.text,
                    wear.raised,
                );
                on.icon(
                    more.centered(icon, icon),
                    Icon::Plus,
                    wear.text,
                    wear.raised,
                );
                on.text_centered(
                    Rect::new(
                        less.right(),
                        rect.y,
                        more.x - less.right(),
                        rect.height - on.of(4.0),
                    ),
                    shown,
                    wear.text,
                    wear.raised,
                );
                on.fill(middle, wear.line, line / 2.0);
                on.fill(
                    Rect {
                        width: (middle.width * share).round(),
                        ..middle
                    },
                    wear.accent,
                    line / 2.0,
                );
            }

            Control::Pick(_, chosen) => {
                let icon = on.of(12.0);

                on.fill(rect, wear.raised, radius);
                on.text_within(
                    Rect {
                        width: (inner.width - icon - on.of(6.0)).max(0.0),
                        ..inner
                    },
                    chosen,
                    wear.text,
                    wear.raised,
                );
                on.icon(
                    Rect::new(inner.right() - icon, rect.y, icon, rect.height).centered(icon, icon),
                    Icon::Down,
                    wear.faint,
                    wear.raised,
                );
            }

            Control::Text(text, unless_said) => {
                on.fill(rect, wear.raised, radius);

                match &self.doing {
                    Some(Doing::Text { key, field: typed }) if *key == field.key => {
                        draw_field(typed, inner, unless_said, true, wear.raised, on);
                    }

                    _ if text.is_empty() => {
                        on.text_within(inner, unless_said, wear.faint, wear.raised);
                    }

                    _ => on.text_within(inner, text, wear.text, wear.raised),
                }
            }

            Control::Chords(chords) => {
                let is_waiting =
                    matches!(&self.doing, Some(Doing::Chord { key }) if *key == field.key);
                let (text, colour) = if is_waiting {
                    ("Press a key…".to_owned(), wear.accent)
                } else if chords.is_empty() {
                    ("Not set".to_owned(), wear.faint)
                } else {
                    let texts: Vec<String> = chords.iter().map(ToString::to_string).collect();

                    (texts.join("  "), wear.text)
                };

                on.fill(rect, wear.raised, radius);
                on.text_centered(inner, &text, colour, wear.raised);
            }

            Control::Themes(_) => {}
        }
    }

    fn place_of(&self, key: &str, fields: &[Field]) -> Option<usize> {
        fields.iter().position(|field| field.key == key)
    }

    fn content(&self, within: Rect, measure: &Measure) -> Rect {
        let padding = measure.of(PADDING);
        let is_narrow = within.width < measure.of(NARROW);
        let left = if is_narrow {
            padding
        } else {
            measure.of(SECTIONS_WIDTH) + 2.0 * padding
        };
        let top = if is_narrow {
            measure.of(CONTROL) + 2.0 * padding
        } else {
            padding
        };
        let width = (within.width - left - padding)
            .min(measure.of(WIDEST))
            .max(0.0);

        Rect::new(
            within.x + left - measure.of(6.0),
            within.y + top - measure.of(6.0),
            width + measure.of(12.0),
            (within.height - top).max(0.0),
        )
    }

    fn section_at(&self, x: f32, y: f32, within: Rect, measure: &Measure) -> Option<Section> {
        sections(within, measure)
            .into_iter()
            .find(|(_, rect)| rect.holds(x, y))
            .map(|(section, _)| section)
    }

    fn placed(
        &self,
        fields: &[Field],
        within: Rect,
        told: &Told<'_>,
        measure: &Measure,
    ) -> Vec<Placed> {
        let content = self.content(within, measure).inset(measure.of(6.0));
        let mut top = content.y - self.scrolled;

        fields
            .iter()
            .map(|field| {
                let height = height_of(field, content.width, told, measure);
                let row = Rect::new(content.x, top.round(), content.width, height);
                let width = control_width(&field.control, measure).min(content.width * 0.55);
                let tall = measure.of(CONTROL).max(measure.letter_height * 1.3);
                let undo = tall;

                top += height;

                Placed {
                    control: Rect::new(
                        (row.right() - width).round(),
                        (row.y + (height - tall) / 2.0).round(),
                        width.round(),
                        tall.round(),
                    ),
                    undo: Rect::new(
                        (row.right() - width - undo - measure.of(4.0)).round(),
                        (row.y + (height - tall) / 2.0).round(),
                        undo,
                        undo,
                    ),
                    row,
                }
            })
            .collect()
    }

    fn most(&self, within: Rect, told: &Told<'_>, measure: &Measure) -> f32 {
        let content = self.content(within, measure);
        let whole: f32 = fields(self.section, told)
            .iter()
            .map(|field| height_of(field, content.width - measure.of(12.0), told, measure))
            .sum();

        (whole + measure.of(PADDING) - content.height).max(0.0)
    }

    fn show_the_focused(&mut self, within: Rect, told: &Told<'_>, measure: &Measure) {
        let fields = fields(self.section, told);
        let placed = self.placed(&fields, within, told, measure);
        let content = self.content(within, measure);

        let Some(at) = placed.get(self.focused) else {
            return;
        };

        let shown = match fields[self.focused].control {
            Control::Themes(_) => cards(at.row, told.themes.len(), measure)
                .get(self.card)
                .copied()
                .unwrap_or(at.row),
            _ => at.row,
        };
        let above = content.y - shown.y + measure.of(8.0);
        let below = shown.bottom() - content.bottom() + measure.of(8.0);
        let by = if above > 0.0 { -above } else { below.max(0.0) };

        self.scroll(by, within, told, measure);
    }
}

fn fields(section: Section, told: &Told<'_>) -> Vec<Field> {
    let config = told.config;
    let made = Config::default();
    let field =
        |key: &str, label: &str, about: &'static str, control: Control, is_said: bool| Field {
            key: key.to_owned(),
            label: label.to_owned(),
            about,
            control,
            is_said,
        };

    match section {
        Section::Appearance => {
            let follows = config.theme.follows_the_desktop();
            let pair = Said::Themes {
                dark: said_or(&config.theme, true, told),
                light: said_or(&config.theme, false, told),
            };
            let one = Said::Text(config.theme.named(told.is_dark).to_owned());
            let mut fields = vec![
                field(
                    "theme",
                    "Follow the desktop",
                    "A theme for light and one for dark",
                    Control::Choice(vec![("One", one), ("Both", pair)], usize::from(follows)),
                    false,
                ),
                field(
                    "window.opacity",
                    "Opacity",
                    "How much shows through the window",
                    Control::Number {
                        value: f64::from(config.window.opacity.of_one()),
                        least: 0.1,
                        most: 1.0,
                        step: 0.05,
                        shown: format!("{:.0} %", config.window.opacity.of_one() * 100.0),
                        is_whole: false,
                    },
                    config.window.opacity != made.window.opacity,
                ),
            ];
            let hint = "Enter wears one, C copies it";

            if follows {
                fields.push(field(
                    "theme",
                    "Dark",
                    hint,
                    Control::Themes(Slot::Dark),
                    false,
                ));
                fields.push(field(
                    "theme",
                    "Light",
                    hint,
                    Control::Themes(Slot::Light),
                    false,
                ));
            } else {
                fields.push(field(
                    "theme",
                    "Themes",
                    hint,
                    Control::Themes(Slot::Only),
                    false,
                ));
            }

            fields
        }

        Section::Font => vec![
            field(
                "font.family",
                "Family",
                "The font text is written in",
                Control::Pick(
                    told.families.to_vec(),
                    config
                        .font
                        .family
                        .clone()
                        .unwrap_or_else(|| "The desktop's".to_owned()),
                ),
                config.font.family.is_some(),
            ),
            field(
                "font.size",
                "Size",
                "In points",
                Control::Number {
                    value: f64::from(config.font.size.points()),
                    least: 4.0,
                    most: 72.0,
                    step: 0.5,
                    shown: format!("{} pt", config.font.size.points()),
                    is_whole: false,
                },
                config.font.size != made.font.size,
            ),
        ],

        Section::Cursor => vec![
            field(
                "cursor.shape",
                "Shape",
                "Until a program chooses another",
                Control::Choice(
                    vec![
                        ("Block", Said::Text("block".to_owned())),
                        ("Beam", Said::Text("beam".to_owned())),
                        ("Underline", Said::Text("underline".to_owned())),
                    ],
                    match config.cursor.shape {
                        CursorShape::Block => 0,
                        CursorShape::Beam => 1,
                        CursorShape::Underline => 2,
                    },
                ),
                config.cursor.shape != made.cursor.shape,
            ),
            field(
                "cursor.blink",
                "Blink",
                "It stops after a while without a key",
                Control::Switch(config.cursor.blink),
                config.cursor.blink != made.cursor.blink,
            ),
        ],

        Section::Window => vec![
            field(
                "window.padding",
                "Padding",
                "The room around the text",
                Control::Number {
                    value: f64::from(config.window.padding),
                    least: 0.0,
                    most: 64.0,
                    step: 1.0,
                    shown: format!("{} px", config.window.padding),
                    is_whole: true,
                },
                config.window.padding != made.window.padding,
            ),
            field(
                "window.gpu",
                "GPU",
                "Part of its name; the next window uses it",
                Control::Text(
                    config.window.gpu.clone().unwrap_or_default(),
                    "The compositor's",
                ),
                config.window.gpu.is_some(),
            ),
        ],

        Section::Terminal => vec![
            field(
                "terminal.shell",
                "Shell",
                "What a new tab runs",
                Control::Text(
                    config
                        .terminal
                        .shell
                        .as_ref()
                        .map(|shell| shell.display().to_string())
                        .unwrap_or_default(),
                    "Yours",
                ),
                config.terminal.shell.is_some(),
            ),
            field(
                "terminal.scrollback-lines",
                "Scrollback",
                "Lines kept once they leave the screen",
                Control::Number {
                    value: config.terminal.scrollback_lines as f64,
                    least: 0.0,
                    most: 100_000.0,
                    step: 1000.0,
                    shown: config.terminal.scrollback_lines.to_string(),
                    is_whole: true,
                },
                config.terminal.scrollback_lines != made.terminal.scrollback_lines,
            ),
            field(
                "terminal.copy-on-select",
                "Copy on select",
                "To the clipboard, not only the selection",
                Control::Switch(config.terminal.copy_on_select),
                config.terminal.copy_on_select != made.terminal.copy_on_select,
            ),
            field(
                "terminal.asks-before-closing",
                "Ask before closing",
                "Where something still runs",
                Control::Switch(config.terminal.asks_before_closing),
                config.terminal.asks_before_closing != made.terminal.asks_before_closing,
            ),
        ],

        Section::Keys => Action::ALL
            .iter()
            .map(|action| {
                field(
                    &format!("keys.{}", action.name()),
                    action.about(),
                    "Enter, then the key; Backspace for none",
                    Control::Chords(config.keys.of(*action)),
                    config.keys.is_said(*action),
                )
            })
            .collect(),
    }
}

fn fields_count(section: Section, told: &Told<'_>) -> usize {
    fields(section, told).len()
}

fn said_or(themes: &Themes, is_dark: bool, told: &Told<'_>) -> String {
    let name = themes.named(is_dark);
    let wanted = if is_dark {
        Appearance::Dark
    } else {
        Appearance::Light
    };
    let is_suited = |name: &str| {
        told.themes
            .iter()
            .any(|(known, theme)| known == name && theme.appearance == wanted)
    };

    if is_suited(name) {
        return name.to_owned();
    }

    let sibling = if is_dark { "vibe-dark" } else { "vibe-light" };

    told.themes
        .iter()
        .map(|(known, _)| known.as_str())
        .find(|known| *known == sibling && is_suited(known))
        .or_else(|| {
            told.themes
                .iter()
                .find(|(_, theme)| theme.appearance == wanted)
                .map(|(known, _)| known.as_str())
        })
        .unwrap_or(name)
        .to_owned()
}

fn stepped(field: &Field, by: f64) -> Option<Said> {
    match &field.control {
        Control::Number {
            value,
            least,
            most,
            step,
            is_whole,
            ..
        } => {
            let next = (((value + by * step) / step).round() * step).clamp(*least, *most);

            Some(if *is_whole {
                Said::Number(next as i64)
            } else {
                Said::Fraction((next * 100.0).round() / 100.0)
            })
        }

        Control::Switch(on) => Some(Said::Yes(!on)),

        Control::Choice(options, chosen) => {
            let next = if by > 0.0 {
                (chosen + 1).min(options.len() - 1)
            } else {
                chosen.saturating_sub(1)
            };

            (next != *chosen).then(|| options[next].1.clone())
        }

        _ => None,
    }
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

fn first_listed(at: usize) -> usize {
    at.saturating_sub(LISTED - 1)
}

fn list_rect(control: Rect, within: Rect, measure: &Measure) -> (Rect, f32) {
    let row = (measure.letter_height * 1.5).round();
    let height = row * (LISTED + 1) as f32;
    let width = control.width.max(measure.of(300.0));
    let below = control.bottom() + measure.of(4.0);
    let top = below
        .min(within.bottom() - height - measure.of(8.0))
        .max(within.y);

    (Rect::new(control.right() - width, top, width, height), row)
}

fn draw_list(
    control: Rect,
    within: Rect,
    families: &[String],
    typed: &TextField,
    at: usize,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let (list, row) = list_rect(control, within, on.measure);
    let aside = on.of(12.0);
    let line = |place: usize| Rect::new(list.x, list.y + row * place as f32, list.width, row);
    let inner = |rect: Rect| {
        Rect::new(
            rect.x + aside,
            rect.y,
            rect.width - 2.0 * aside,
            rect.height,
        )
    };
    let first = first_listed(at);

    on.card(list, wear.raised, on.of(10.0));
    draw_field(
        typed,
        inner(line(0)),
        "Type to find one",
        true,
        wear.raised,
        on,
    );

    for (place, family) in matching(families, &typed.text)
        .into_iter()
        .enumerate()
        .skip(first)
        .take(LISTED)
    {
        let rect = line(place - first + 1);
        let is_chosen = place == at;
        let behind = if is_chosen { wear.accent } else { wear.raised };
        let colour = if is_chosen { wear.on_accent } else { wear.text };

        if is_chosen {
            on.fill(rect.inset(on.of(2.0)), behind, on.of(6.0));
        }

        on.text_within(inner(rect), family, colour, behind);
    }
}

fn draw_scrollbar(content: Rect, scrolled: f32, most: f32, on: &mut Sketch<'_>) {
    let width = on.of(4.0);
    let height = (content.height * content.height / (content.height + most)).max(on.of(24.0));
    let top = content.y + (content.height - height) * scrolled / most;

    on.faded(
        Rect::new(
            content.right() + on.of(4.0),
            top.round(),
            width,
            height.round(),
        ),
        on.wear.faint,
        0.5,
        width / 2.0,
    );
}

fn sections(within: Rect, measure: &Measure) -> Vec<(Section, Rect)> {
    let padding = measure.of(PADDING);
    let row = measure.of(CONTROL + 4.0).max(measure.letter_height * 1.5);

    if within.width < measure.of(NARROW) {
        let each = ((within.width - 2.0 * padding) / Section::ALL.len() as f32).floor();

        return (0..)
            .zip(Section::ALL)
            .map(|(place, section)| {
                let left = within.x + padding + each * place as f32;

                (section, Rect::new(left, within.y + padding, each, row))
            })
            .collect();
    }

    (0..)
        .zip(Section::ALL)
        .map(|(place, section)| {
            let top = within.y + padding + (row + measure.of(4.0)) * place as f32;

            (
                section,
                Rect::new(within.x + padding, top, measure.of(SECTIONS_WIDTH), row),
            )
        })
        .collect()
}

fn height_of(field: &Field, width: f32, told: &Told<'_>, measure: &Measure) -> f32 {
    match field.control {
        Control::Themes(_) => {
            let across = cards_across(width, measure);
            let down = told.themes.len().div_ceil(across) as f32;
            let gap = measure.of(14.0);

            measure.letter_height * 1.8 + down * (card_height(measure) + gap) + gap
        }

        _ => measure.of(ROW).max(measure.letter_height * 2.8),
    }
}

fn control_width(control: &Control, measure: &Measure) -> f32 {
    match control {
        Control::Switch(_) => measure.of(52.0),

        Control::Choice(options, _) => options
            .iter()
            .map(|(name, _)| measure.width_of(name) + measure.of(24.0))
            .sum(),

        Control::Number { .. } => measure.of(168.0).max(measure.letter_width * 14.0),
        Control::Pick(..) | Control::Text(..) => measure.of(260.0),
        Control::Chords(_) => measure.of(260.0).max(measure.letter_width * 24.0),
        Control::Themes(_) => 0.0,
    }
}

fn choices(rect: Rect, options: &[(&'static str, Said)], measure: &Measure) -> Vec<Rect> {
    let wanted: Vec<f32> = options
        .iter()
        .map(|(name, _)| measure.width_of(name) + measure.of(24.0))
        .collect();
    let share = rect.width / wanted.iter().sum::<f32>().max(1.0);
    let mut left = rect.x;

    wanted
        .into_iter()
        .map(|width| {
            let part = Rect::new(left, rect.y, width * share, rect.height);

            left += part.width;
            part
        })
        .collect()
}

fn steps(rect: Rect) -> (Rect, Rect) {
    let side = rect.height;

    (
        Rect::new(rect.x, rect.y, side, side),
        Rect::new(rect.right() - side, rect.y, side, side),
    )
}

fn card_height(measure: &Measure) -> f32 {
    measure.of(CARD_HEIGHT).max(measure.letter_height * 6.6)
}

fn cards_across(width: f32, measure: &Measure) -> usize {
    let gap = measure.of(14.0);

    (((width + gap) / (measure.of(CARD_WIDTH) + gap)) as usize).max(1)
}

fn cards(row: Rect, count: usize, measure: &Measure) -> Vec<Rect> {
    let across = cards_across(row.width, measure);
    let gap = measure.of(14.0);
    let width = ((row.width + gap) / across as f32 - gap).floor();
    let height = card_height(measure);
    let top = row.y + measure.letter_height * 1.8;

    (0..count)
        .map(|place| {
            Rect::new(
                row.x + (width + gap) * (place % across) as f32,
                (top + (height + gap) * (place / across) as f32).round(),
                width,
                height,
            )
        })
        .collect()
}

fn copy_button(card: Rect, measure: &Measure) -> Rect {
    let side = measure.of(26.0);
    let aside = measure.of(6.0);

    Rect::new(card.right() - side - aside, card.y + aside, side, side)
}

fn draw_card(
    card: Rect,
    name: &str,
    theme: &Theme,
    is_worn: bool,
    is_focused: bool,
    on: &mut Sketch<'_>,
) {
    let wear = Wear::of(theme);
    let ours = *on.wear;
    let radius = on.of(10.0);
    let aside = on.of(12.0);
    let letter = on.measure.letter_height;
    let width = on.measure.letter_width;
    let ground = theme.background;
    let left = card.x + aside;
    let line = |place: f32| card.y + aside + letter * 1.2 * place;
    let rows: [&[(f32, &str, vibeterm_core::Rgb)]; 3] = [
        &[
            (0.0, "~", theme.normal[4]),
            (2.0, "ls", theme.foreground),
            (5.0, "-a", theme.normal[6]),
        ],
        &[
            (0.0, "src", theme.normal[4]),
            (5.0, "run.sh", theme.normal[2]),
        ],
        &[
            (0.0, "error", theme.normal[1]),
            (6.0, "in", theme.foreground),
            (9.0, "it", theme.normal[3]),
        ],
    ];

    on.fill(card, ground, radius);

    for (place, row) in rows.iter().enumerate() {
        for (column, text, colour) in *row {
            on.text(
                left + column * width,
                line(place as f32),
                text,
                *colour,
                ground,
            );
        }
    }

    let dot = on.of(10.0);
    let named = theme.normal.iter().skip(1).take(6);

    for (place, colour) in named.enumerate() {
        let left = left + (dot + on.of(5.0)) * place as f32;
        let top = card.bottom() - aside - dot;

        on.fill(Rect::new(left, top, dot, dot), *colour, dot / 2.0);
    }

    let copy = copy_button(card, on.measure);
    let icon = on.of(13.0);

    on.icon(copy.centered(icon, icon), Icon::Copy, wear.faint, ground);

    let name_width = card.right() - aside - (left + (dot + on.of(5.0)) * 6.0 + on.of(4.0));
    let fitted = on.measure.fitted(name, name_width);
    let told = on.measure.width_of(&fitted);

    on.text(
        card.right() - aside - told,
        card.bottom() - aside - (letter + dot) / 2.0,
        &fitted,
        wear.faint,
        ground,
    );

    let edge = if is_worn { ours.accent } else { ours.line };
    let thick = if is_worn { on.of(2.0) } else { on.of(1.0) }.max(1.0);

    on.border(card, edge, radius, thick);

    if is_focused {
        on.border(
            card.inset(-on.of(4.0)),
            ours.accent,
            radius + on.of(4.0),
            on.of(2.0).max(1.0),
        );
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_config::{Change, Config, Said, Settings};
    use vibeterm_core::{Key, KeyEvent, Modifiers};
    use vibeterm_theme::{Catalog, Theme};

    use super::{Asked, Panel, Section, Told, fields};
    use crate::{Measure, Rect, Sketch, Wear};

    const MEASURE: Measure = Measure {
        scale: 1.0,
        letter_width: 8.0,
        letter_height: 18.0,
    };
    const WINDOW: Rect = Rect::new(0.0, 40.0, 900.0, 600.0);

    fn themes() -> Vec<(String, Theme)> {
        let catalog = Catalog::shipped();

        catalog
            .names()
            .map(|name| (name.to_owned(), catalog.theme(name).unwrap().clone()))
            .collect()
    }

    fn with<R>(config: &Config, done: impl FnOnce(&Told<'_>) -> R) -> R {
        let themes = themes();
        let families = ["Iosevka", "Mono One", "Mono Two"].map(str::to_owned);

        done(&Told {
            config,
            themes: &themes,
            families: &families,
            is_dark: true,
        })
    }

    fn press(panel: &mut Panel, told: &Told<'_>, key: Key) -> Vec<Asked> {
        let text = match key {
            Key::Letter(letter) => letter.to_string(),
            _ => String::new(),
        };
        let event = KeyEvent {
            text,
            ..KeyEvent::pressed(key, Modifiers::NONE)
        };

        panel.typed(&event, WINDOW, told, &MEASURE)
    }

    fn taken(config: &Config, asked: &[Asked]) -> Config {
        let mut text = toml::to_string(config).unwrap();

        for asked in asked {
            let Asked::Change(change) = asked else {
                continue;
            };

            text = change.made_to(&text).unwrap();
        }

        let settings = Settings::parsed(&text).unwrap();

        assert_eq!(settings.strangers, []);
        settings.config
    }

    #[test]
    fn every_control_says_what_the_settings_file_can_hold() {
        let config = Config::default();

        with(&config, |told| {
            for section in Section::ALL {
                for place in 0..fields(section, told).len() {
                    for key in [Key::Left, Key::Right, Key::Enter] {
                        let mut panel = Panel {
                            section,
                            focused: place,
                            ..Panel::default()
                        };
                        let asked = press(&mut panel, told, key);

                        taken(&config, &asked);
                    }
                }
            }
        });
    }

    #[test]
    fn a_setting_changed_can_be_put_back_as_it_is_made() {
        let config = taken(
            &Config::default(),
            &[Asked::Change(Change::of("font.size", Said::Fraction(20.0)))],
        );

        with(&config, |told| {
            let mut panel = Panel {
                section: Section::Font,
                focused: 1,
                ..Panel::default()
            };
            let asked = press(&mut panel, told, Key::Backspace);

            assert_eq!(
                taken(&config, &asked).font.size,
                Config::default().font.size
            );
        });
    }

    #[test]
    fn a_family_is_found_by_typing_and_a_key_is_bound_by_pressing_it() {
        let config = Config::default();

        with(&config, |told| {
            let mut panel = Panel::default();

            panel.go_to(Section::Font);
            press(&mut panel, told, Key::Enter);

            for letter in "two".chars() {
                press(&mut panel, told, Key::Letter(letter));
            }

            let asked = press(&mut panel, told, Key::Enter);

            assert_eq!(
                taken(&config, &asked).font.family.as_deref(),
                Some("Mono Two")
            );

            panel.go_to(Section::Keys);
            press(&mut panel, told, Key::Enter);

            assert!(panel.is_typing());

            let asked = press(&mut panel, told, Key::Function(9));

            assert_eq!(
                taken(&config, &asked)
                    .keys
                    .of(vibeterm_config::Action::Copy)
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<String>>(),
                ["f9"]
            );
        });
    }

    #[test]
    fn the_focused_field_is_always_in_sight_and_everything_is_drawn_within_the_window() {
        let config = Config::default();
        let themes = themes();
        let wear = Wear::of(&themes[0].1);

        with(&config, |told| {
            let mut panel = Panel::default();

            panel.go_to(Section::Keys);

            for _ in 0..40 {
                press(&mut panel, told, Key::Tab);

                let fields = fields(Section::Keys, told);
                let content = panel.content(WINDOW, &MEASURE);
                let row = panel.placed(&fields, WINDOW, told, &MEASURE)[panel.focused].row;

                assert!(row.y >= content.y && row.bottom() <= content.bottom());
            }

            let mut sketch = Sketch::new(&wear, &MEASURE);

            for section in Section::ALL {
                panel.go_to(section);
                panel.draw(WINDOW, told, &mut sketch);
            }

            assert!(sketch.shapes.len() > 100);
        });
    }

    #[test]
    fn a_click_does_what_it_is_on() {
        let config = Config::default();

        with(&config, |told| {
            let mut panel = Panel::default();

            panel.go_to(Section::Cursor);

            let fields = fields(Section::Cursor, told);
            let blink = panel.placed(&fields, WINDOW, told, &MEASURE)[1].control;
            let asked = panel.pressed(blink.x + 5.0, blink.y + 5.0, WINDOW, told, &MEASURE);

            assert!(taken(&config, &asked).cursor.blink);

            let (_, font) = super::sections(WINDOW, &MEASURE)[1];

            panel.pressed(font.x + 5.0, font.y + 5.0, WINDOW, told, &MEASURE);

            assert_eq!(panel.section(), Section::Font);
        });
    }
}
