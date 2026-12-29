mod controls;
mod faces;
mod fields;
mod keyboard;
mod page;
mod pictures;

use controls::{Style, can_copy_at, families_in, is_pictured, options_in, steps, track_of};
use faces::Face;
use fields::{Control, Field, is_of};
use page::{Asked as Sought, Page};
use vibeterm_config::{Change, Chord, Config, Design, Said, Themes};
use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};
use vibeterm_theme::Theme;

use crate::{
    Along, Entrance, Glider, Ink, Measure, Rect, Room, Sketch, TextField, overlay::draw_field,
    sketch::named,
};

const LISTED: usize = 9;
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

const INTERFACE: &str = "font.interface";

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

impl Around<'_> {
    fn design(&self) -> Design {
        self.room.design
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Leave,
    Seek,
    Nav(Option<Section>),
    Held(Modifiers),
    Modifier(Modifiers),
    Undo(usize),
    Option(usize, usize),
    Less(usize),
    More(usize),
    Slider(usize),
    Card(usize, usize),
    Copy(usize, usize),
    Family(usize, usize),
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
            | Self::Card(place, _)
            | Self::Copy(place, _)
            | Self::Family(place, _)
            | Self::Control(place)
            | Self::Row(place) => Some(place),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    section: Option<Section>,
    focused: Option<usize>,
    card: usize,
    is_among_the_cards: bool,
    scrolled: f32,
    seek: TextField,
    struck: Option<Chord>,
    held: Modifiers,
    doing: Option<Doing>,
    hover: Option<Hit>,
    sliding: Option<String>,
    is_scrolled_by_hand: bool,
    has_the_keys: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            section: None,
            focused: None,
            card: 0,
            is_among_the_cards: false,
            scrolled: 0.0,
            seek: TextField::default(),
            struck: None,
            held: keyboard::unless_chosen(),
            doing: None,
            hover: None,
            sliding: None,
            is_scrolled_by_hand: false,
            has_the_keys: true,
        }
    }
}

const fn has_every_section_in_one(design: Design) -> bool {
    matches!(design, Design::Beside | Design::Ledger)
}

const fn chooses_from_the_start(design: Design) -> bool {
    matches!(design, Design::Hairline | Design::Ledger)
}

impl Panel {
    pub fn for_a(design: Design) -> Self {
        Self {
            section: matches!(design, Design::Rail | Design::Island).then_some(Section::Appearance),
            ..Self::default()
        }
    }

    pub fn beside_the_terminal(design: Design, body: Rect, measure: &Measure) -> f32 {
        page::sheet_width(design, body, measure)
    }

    pub const fn covers_the_terminal(design: Design) -> bool {
        matches!(design, Design::Rail | Design::Ledger)
    }

    pub const fn has_the_keys(&self) -> bool {
        self.has_the_keys
    }

    pub const fn take_the_keys(&mut self) {
        self.has_the_keys = true;
    }

    pub fn give_the_keys_back(&mut self) {
        self.has_the_keys = false;
        self.doing = None;
    }

    pub fn is_typing(&self) -> bool {
        self.doing.is_some()
    }

    pub fn is_sliding(&self) -> bool {
        self.sliding.is_some()
    }

    fn is_seeking(&self) -> bool {
        self.struck.is_some() || !self.seek.text.trim().is_empty()
    }

    fn at(&self) -> usize {
        self.focused.unwrap_or(0)
    }

    pub fn wear_another_design(&mut self, around: &Around<'_>) {
        *self = Self {
            has_the_keys: self.has_the_keys,
            ..Self::for_a(around.design())
        };

        if chooses_from_the_start(around.design()) || has_every_section_in_one(around.design()) {
            self.section = None;
        }

        let place = self
            .fields(around)
            .iter()
            .position(|field| matches!(field.control, Control::Designs(_)));

        self.focused = place;
        self.show_the_focused(around);
    }

    fn fields(&self, around: &Around<'_>) -> Vec<Field> {
        let told = &around.told;
        let design = around.design();

        let listed = match self.section {
            Some(section) if !self.is_seeking() && !has_every_section_in_one(design) => {
                fields::of(section, told)
            }

            _ => fields::all(told),
        };

        let words = self.seek.text.trim();
        let names_with = |words: &str| -> Vec<usize> {
            (0..told.themes.len())
                .filter(|place| told.themes[*place].0.contains(&words.to_lowercase()))
                .collect()
        };

        listed
            .into_iter()
            .filter_map(|field| {
                if let Some(struck) = self.struck {
                    return field.is_struck_by(struck).then_some(field);
                }

                if words.is_empty() || field.answers_to(words) {
                    return Some(field);
                }

                let Control::Themes(_) = field.control else {
                    return None;
                };
                let names = names_with(words);

                (!names.is_empty()).then_some(Field {
                    control: Control::Themes(names),
                    ..field
                })
            })
            .filter(|field| {
                design != Design::Island
                    || self.is_seeking()
                    || field.section != Section::Keys
                    || keyboard::is_struck_with(field, self.held)
            })
            .flat_map(|field| {
                if design == Design::Rail {
                    by_day_and_by_night(field, told)
                } else {
                    vec![field]
                }
            })
            .collect()
    }

    fn page(&self, fields: &[Field], around: &Around<'_>) -> Page {
        Page::of(
            &Sought {
                fields,
                section: self.section,
                is_seeking: self.is_seeking(),
                scrolled: self.scrolled,
                focused: self.at(),
            },
            around,
        )
    }

    pub fn scroll(&mut self, by: f32, is_by_hand: bool, around: &Around<'_>) {
        let page = self.page(&self.fields(around), around);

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

        let fields = self.fields(around);
        let focused = self
            .focused
            .or_else(|| chooses_from_the_start(around.design()).then_some(0))
            .and_then(|place| fields.get(place));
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
                self.go_to_the_next(held.has(Modifiers::SHIFT), &fields, around);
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

    fn go_to_the_next(&mut self, is_back: bool, fields: &[Field], around: &Around<'_>) {
        let has_all = around.design() == Design::Hairline;
        let stops: Vec<Option<Section>> = has_all
            .then_some(None)
            .into_iter()
            .chain(Section::ALL.map(Some))
            .collect();
        let shown = if has_every_section_in_one(around.design()) {
            self.focused
                .and_then(|place| fields.get(place))
                .map(|field| field.section)
                .or_else(|| {
                    self.page(fields, around)
                        .section_seen(fields, around.measure)
                })
        } else {
            self.section
        };

        let place = stops.iter().position(|stop| *stop == shown).unwrap_or(0);
        let step = if is_back { stops.len() - 1 } else { 1 };

        self.go_to(stops[(place + step) % stops.len()], around);
    }

    fn go_to(&mut self, section: Option<Section>, around: &Around<'_>) {
        self.seek_nothing();
        self.card = 0;

        if !has_every_section_in_one(around.design()) {
            self.section = section;
            return;
        }

        let fields = self.fields(around);

        let Some(first) = fields
            .iter()
            .position(|field| Some(field.section) == section)
        else {
            return;
        };
        let page = self.page(&fields, around);
        let above = around.measure.of(if around.design() == Design::Beside {
            36.0
        } else {
            40.0
        });

        self.focused = chooses_from_the_start(around.design()).then_some(first);
        self.scrolled =
            (page.scrolled + page.items[first].row.y - page.view.y - above).clamp(0.0, page.most);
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
            if !self.step(is_down, fields, &page, around.design()) {
                break;
            }
        }
    }

    fn step(&mut self, is_down: bool, fields: &[Field], page: &Page, design: Design) -> bool {
        let Some(place) = self
            .focused
            .or_else(|| chooses_from_the_start(design).then_some(0))
        else {
            if is_down {
                self.enter(0, true, fields, page, design);
            }

            return is_down;
        };

        let place = place.min(fields.len() - 1);
        let cards = page.items[place].cards;

        if cards.count > 0 && (self.is_among_the_cards || design != Design::Ledger) {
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

            if !is_down && design == Design::Ledger {
                self.is_among_the_cards = false;
                return true;
            }
        } else if cards.count > 0 && is_down {
            self.is_among_the_cards = true;
            self.card = 0;
            self.focused = Some(place);
            return true;
        }

        if is_down {
            if place + 1 == fields.len() {
                return false;
            }

            self.enter(place + 1, true, fields, page, design);
        } else if place > 0 {
            self.enter(place - 1, false, fields, page, design);
        } else {
            self.focused = None;
            self.is_among_the_cards = false;
            return false;
        }

        true
    }

    fn enter(
        &mut self,
        place: usize,
        is_from_above: bool,
        fields: &[Field],
        page: &Page,
        design: Design,
    ) {
        let cards = page.items[place].cards;
        let has_cards = matches!(fields[place].control, Control::Themes(_));

        self.focused = Some(place);
        self.is_among_the_cards = has_cards && (design != Design::Ledger || !is_from_above);
        self.card = if is_from_above {
            0
        } else {
            cards.count.saturating_sub(1)
        };
    }

    fn turn(&mut self, field: &Field, by: f64) -> Vec<Asked> {
        if let Control::Themes(names) = &field.control {
            self.card = if by > 0.0 {
                (self.card + 1).min(names.len().saturating_sub(1))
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

            Control::Designs(design) => {
                let place = Design::ALL
                    .iter()
                    .position(|one| one == design)
                    .unwrap_or(0);
                let next = Design::ALL[(place + 1) % Design::ALL.len()];

                return vec![changed(&key, Said::Text(next.name().to_owned()))];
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

            Control::Themes(names) => {
                return names
                    .get(self.card)
                    .and_then(|name| worn(*name, &around.told))
                    .into_iter()
                    .collect();
            }

            Control::Number { .. } => None,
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
                    Key::PageDown => at = (at + LISTED).min(last),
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
        match &mut self.doing {
            Some(Doing::Text { field, .. } | Doing::List { typed: field, .. }) => {
                field.insert(text);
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
        let design = around.design();
        let is_here = page.areas.iter().any(|area| area.holds(x, y))
            || page.nav.iter().any(|(_, rect)| rect.holds(x, y));

        if !is_here {
            return None;
        }

        if page.leave.holds(x, y) {
            return Some(Hit::Leave);
        }

        if page.seek.holds(x, y) {
            return Some(Hit::Seek);
        }

        if let Some((section, _)) = page.nav.iter().find(|(_, rect)| rect.holds(x, y)) {
            return Some(Hit::Nav(*section));
        }

        let is_in_the_inspector = page.inspector.holds(x, y);

        if !page.view.holds(x, y) && !is_in_the_inspector {
            return Some(Hit::Nothing);
        }

        if let Some(keyboard) = &page.keyboard {
            let chip = keyboard
                .chips(&around.told, measure)
                .into_iter()
                .find(|chip| chip.rect.holds(x, y));

            if let Some(chip) = chip {
                return Some(Hit::Held(chip.held));
            }

            if let Some(modifier) = keyboard.modifier_at(x, y, measure) {
                return Some(Hit::Modifier(modifier));
            }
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
                    let is_on_copy =
                        can_copy_at(rect, design, measure).is_some_and(|copy| copy.holds(x, y));

                    return Some(if is_on_copy {
                        Hit::Copy(place, card)
                    } else {
                        Hit::Card(place, card)
                    });
                }

                if item.control.holds(x, y) {
                    return Some(hit_in(place, field, item.control, (x, y), around));
                }

                (!is_in_the_inspector && item.row.holds(x, y)).then_some(Hit::Row(place))
            });

        hit.or(Some(Hit::Nothing))
    }

    pub fn holds(&self, x: f32, y: f32, around: &Around<'_>) -> bool {
        let fields = self.fields(around);
        let page = self.page(&fields, around);

        self.list_rect(&fields, &page, around)
            .is_some_and(|(list, _)| list.holds(x, y))
            || self.hit(x, y, &fields, &page, around).is_some()
    }

    pub fn point(&mut self, at: Option<(f32, f32)>, around: &Around<'_>) -> bool {
        let hover = at.and_then(|(x, y)| {
            let fields = self.fields(around);
            let page = self.page(&fields, around);

            if self.list_rect(&fields, &page, around).is_some() {
                return None;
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
            None | Some(Hit::Nothing | Hit::Row(_) | Hit::Seek)
        )
    }

    pub fn is_over_what_is_typed(&self) -> bool {
        self.hover == Some(Hit::Seek)
    }

    pub fn tries<'a>(&self, around: &Around<'a>) -> Option<&'a str> {
        let design = around.design();

        if matches!(design, Design::Rail | Design::Island) {
            return None;
        }

        let is_by_key = chooses_from_the_start(design) && self.is_among_the_cards;
        let (place, card) = match self.hover {
            Some(Hit::Card(place, card)) => (place, card),
            _ if is_by_key => (self.focused?, self.card),
            _ => return None,
        };
        let fields = self.fields(around);

        let Control::Themes(names) = &fields.get(place)?.control else {
            return None;
        };

        names
            .get(card)
            .and_then(|name| around.told.themes.get(*name))
            .map(|(name, _)| name.as_str())
    }

    pub fn pressed(&mut self, x: f32, y: f32, around: &Around<'_>) -> Vec<Asked> {
        let fields = self.fields(around);
        let page = self.page(&fields, around);

        self.is_scrolled_by_hand = false;

        if let Some((list, row)) = self.list_rect(&fields, &page, around)
            && let Some(Doing::List { key, typed, at }) = self.doing.take()
        {
            if !list.holds(x, y) {
                return Vec::new();
            }

            let line = ((y - list.y) / row) as usize;

            return line
                .checked_sub(1)
                .and_then(|line| {
                    matching(around.told.families_for(&key), &typed.text)
                        .get(first_listed(at) + line)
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

            _ => Vec::new(),
        };

        let Some(hit) = hit else {
            return asked;
        };

        if let Some(place) = hit.place() {
            self.focused = Some(place);
            self.is_among_the_cards = matches!(hit, Hit::Card(..) | Hit::Copy(..));
        }

        let field = hit.place().and_then(|place| fields.get(place));

        match (hit, field) {
            (Hit::Leave, _) => asked.push(Asked::Leave),
            (Hit::Nav(section), _) => self.go_to(section, around),

            (Hit::Seek, _) => {
                self.focused = None;
                self.is_among_the_cards = false;
            }

            (Hit::Held(held), _) => {
                self.held = held;
                self.focused = None;
            }

            (Hit::Modifier(modifier), _) => {
                self.held = if self.held.has(modifier) {
                    self.held & !modifier
                } else {
                    self.held | modifier
                };
                self.focused = None;
            }

            (Hit::Undo(_), Some(field)) => asked.push(changed(&field.key, Said::AsMade)),

            (Hit::Option(_, option), Some(field)) => {
                asked.extend(option_chosen(field, option));
            }

            (Hit::Less(_), Some(field)) => asked.extend(self.turn(field, -1.0)),
            (Hit::More(_), Some(field)) => asked.extend(self.turn(field, 1.0)),

            (Hit::Slider(place), Some(field)) => {
                self.sliding = Some(field.key.clone());
                asked.extend(slid_to(field, page.items[place].control, x, around));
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

            (Hit::Family(_, family), Some(field)) => {
                if let Control::Pick(options, _) = &field.control {
                    asked.extend(
                        options
                            .get(family)
                            .map(|family| changed(&field.key, Said::Text(family.clone()))),
                    );
                }
            }

            (Hit::Control(_), Some(field)) => asked.extend(self.press(field, around)),
            _ => {}
        }

        asked
    }

    pub fn slid(&mut self, x: f32, around: &Around<'_>) -> Vec<Asked> {
        let Some(key) = &self.sliding else {
            return Vec::new();
        };
        let fields = self.fields(around);
        let page = self.page(&fields, around);

        fields
            .iter()
            .zip(&page.items)
            .find(|(field, _)| field.key == *key)
            .and_then(|(field, item)| slid_to(field, item.control, x, around))
            .into_iter()
            .collect()
    }

    pub fn let_go(&mut self) {
        self.sliding = None;
    }

    pub fn draw(&self, around: &Around<'_>, on: &mut Sketch<'_>) {
        let fields = self.fields(around);
        let page = self.page(&fields, around);
        let style = Style {
            is_slid: self.is_sliding(),
            ..Style::of(around.design(), on.wear, on.measure)
        };

        Face {
            panel: self,
            fields: &fields,
            page: &page,
            around,
            style,
        }
        .draw(on);

        if let Some((list, row)) = self.list_rect(&fields, &page, around)
            && let Some(Doing::List { key, typed, at }) = &self.doing
        {
            draw_list(
                list,
                row,
                around.told.families_for(key),
                typed,
                *at,
                style.radius,
                on,
            );
        }
    }

    fn list_rect(&self, fields: &[Field], page: &Page, around: &Around<'_>) -> Option<(Rect, f32)> {
        let Some(Doing::List { key, .. }) = &self.doing else {
            return None;
        };
        let measure = around.measure;
        let place = fields.iter().position(|field| field.key == *key)?;
        let control = page.items[place].control;

        let row = (measure.plain.height * 1.6).round();
        let height = row * (LISTED + 1) as f32;
        let width = control.width.max(measure.of(280.0));
        let body = around.room.body;
        let below = control.bottom() + measure.of(4.0);

        let top = below
            .min(body.bottom() - height - measure.of(8.0))
            .max(body.y);
        let left = (control.right() - width).max(body.x + measure.of(8.0));

        Some((Rect::new(left, top, width, height), row))
    }

    fn show_the_focused(&mut self, around: &Around<'_>) {
        let fields = self.fields(around);
        let page = self.page(&fields, around);
        let margin = around.measure.of(40.0).min(page.view.height / 4.0);

        self.scrolled = page.scrolled;

        let Some(item) = page
            .items
            .get(self.at())
            .filter(|_| self.focused.is_some() || chooses_from_the_start(around.design()))
        else {
            return;
        };

        let shown = if self.is_among_the_cards && item.cards.count > 0 {
            item.cards.rect(self.card)
        } else {
            item.row
        };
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
    around: &Around<'_>,
) -> Hit {
    let measure = around.measure;
    let design = around.design();

    let parts = options_in(field, control, design, measure);

    if !parts.is_empty() {
        return parts
            .iter()
            .position(|part| part.holds(x, y))
            .map_or(Hit::Row(place), |option| Hit::Option(place, option));
    }

    match &field.control {
        Control::Number { is_slid: true, .. } => Hit::Slider(place),

        Control::Number { .. } => {
            let (less, more) = steps(control);

            if less.holds(x, y) {
                Hit::Less(place)
            } else if more.holds(x, y) {
                Hit::More(place)
            } else {
                Hit::Row(place)
            }
        }

        Control::Pick(..) => families_in(field, control, design)
            .into_iter()
            .find(|(_, rect)| rect.holds(x, y))
            .map_or(Hit::Control(place), |(family, _)| {
                Hit::Family(place, family)
            }),

        _ => Hit::Control(place),
    }
}

fn option_chosen(field: &Field, option: usize) -> Option<Asked> {
    let said = match &field.control {
        Control::Choice(options, chosen) => options
            .get(option)
            .filter(|_| option != *chosen)
            .map(|(_, said)| said.clone())?,

        Control::Designs(design) => {
            let wanted = *Design::ALL.get(option)?;

            (wanted != *design).then(|| Said::Text(wanted.name().to_owned()))?
        }

        Control::Switch { is_on, turned } if is_pictured(field, Design::Island) => {
            (usize::from(*is_on) != option).then(|| turned.clone())?
        }

        _ => return None,
    };

    Some(changed(&field.key, said))
}

fn slid_to(field: &Field, control: Rect, x: f32, around: &Around<'_>) -> Option<Asked> {
    let track = track_of(control, around.measure);
    let share = f64::from((x - track.x) / track.width);

    field
        .control
        .at_a_share(share)
        .map(|said| changed(&field.key, said))
}

fn changed(key: &str, said: Said) -> Asked {
    Asked::Change(Change::of(key, said))
}

fn by_day_and_by_night(field: Field, told: &Told<'_>) -> Vec<Field> {
    let Control::Themes(names) = &field.control else {
        return vec![field];
    };
    let follows = told.config.theme.follows_the_desktop();
    let labels = if follows {
        [("By night", true), ("By day", false)]
    } else {
        [("Dark", true), ("Light", false)]
    };

    labels
        .into_iter()
        .map(|(label, is_dark)| {
            let names: Vec<usize> = names
                .iter()
                .copied()
                .filter(|name| is_of(&told.themes[*name].1, is_dark))
                .collect();

            Field {
                label,
                about: if is_dark { field.about } else { "" },
                control: Control::Themes(names),
                ..field.clone()
            }
        })
        .filter(|field| matches!(&field.control, Control::Themes(names) if !names.is_empty()))
        .collect()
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

fn first_listed(at: usize) -> usize {
    at.saturating_sub(LISTED - 1)
}

fn draw_list(
    list: Rect,
    row: f32,
    families: &[String],
    typed: &TextField,
    at: usize,
    radius: f32,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let aside = on.of(12.0);

    let line = |place: usize| Rect::new(list.x, list.y + row * place as f32, list.width, row);
    let inner = |rect: Rect| Rect {
        x: rect.x + aside,
        width: rect.width - 2.0 * aside,
        ..rect
    };
    let first = first_listed(at);

    on.enter(Entrance::List, (0.0, -6.0));
    on.card(
        list,
        wear.raised,
        if radius > 0.0 { on.of(9.0) } else { 0.0 },
    );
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

        let ink = if place == at {
            on.gliding(
                Glider::Of(named("listed")),
                Along::Down,
                rect.inset(on.of(2.0)),
                wear.accent,
                (radius - on.of(1.0)).max(0.0),
            );
            Ink::of(wear.on_accent, wear.accent)
        } else {
            Ink::of(wear.text, wear.raised)
        };

        on.left(inner(rect), family, ink);
    }

    on.entered();
}

#[cfg(test)]
mod tests;
