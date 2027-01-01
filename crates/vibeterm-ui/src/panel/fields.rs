use std::{borrow::Cow, iter};

use vibeterm_config::{
    Action, Bell, Change, Chord, Config, CursorMotion, CursorShape, CursorSpeed, Dimming, FontSize,
    Hinting, HostColour, HostRule, Length, Menu, MenuItem, Opacity, PasteWarning, RightClick, Said,
    ScrollbarShown, Spacing, Start, Strokes, TabStripShown, TabStyle, TabsAt, Themes, Thickness,
    WheelLines,
};
use vibeterm_theme::{Appearance, Theme};

use super::{FAMILY, Section, Shown, Told};

const FOLLOWS: &str = "One theme by day and one by night";
const SAID_ON_THE_COMMAND_LINE: &str = "Said on the command line, which holds it in this window";
const TO_BIND: &str = "Enter, then the keys; Backspace for none; several strokes in the file";
const THEME: &str = "theme";
const THE_FILE: &str = "The settings file";
const PRESETS: [&str; 2] = ["Everything", "A short menu"];
const KINDS: [&str; 3] = ["All", "Dark", "Light"];
pub const KIND: &str = "kind of themes";
pub const FILE: &str = "the file";
pub const CURSOR: &str = "Cursor";
pub const REMOVE: &str = "Remove";
pub(super) const WORD_BREAKS: &str = "terminal.word-breaks";
const SENT: &str = "send";
const HOSTS: &str = "hosts";
const LABELS: &str = "labels";
const PLACES: &[(Section, &str, &[&str])] = &[
    (Section::Appearance, "Theme", &[THEME]),
    (
        Section::Appearance,
        "Window",
        &["window.opacity", "window.blur", "window.padding"],
    ),
    (
        Section::Appearance,
        "Tabs and panes",
        &[
            "window.tabs",
            "window.tab-strip",
            "window.tabs-at",
            "window.host-colours",
            "window.dim-panes",
            "font.interface",
        ],
    ),
    (
        Section::Text,
        "Font",
        &[
            "font.family",
            "font.size",
            "font.weight",
            "font.bold-weight",
        ],
    ),
    (
        Section::Text,
        "Spacing",
        &["font.letter-spacing", "font.line-spacing"],
    ),
    (
        Section::Text,
        "Details",
        &["font.ligatures", "font.features", "font.hinting"],
    ),
    (
        Section::Text,
        "Other faces",
        &[
            "font.bold",
            "font.italic",
            "font.bold-italic",
            "font.fallback",
        ],
    ),
    (
        Section::Text,
        CURSOR,
        &[
            "cursor.shape",
            "cursor.blink",
            "cursor.motion",
            "cursor.speed",
        ],
    ),
    (
        Section::Mouse,
        "Right click",
        &["terminal.right-click", "terminal.web-search"],
    ),
    (Section::Mouse, "Menu items", &["menu.hides"]),
    (
        Section::Mouse,
        "Selecting",
        &[
            "terminal.copy-on-select",
            WORD_BREAKS,
            "terminal.click-moves-cursor",
        ],
    ),
    (
        Section::Mouse,
        "Pasting",
        &["terminal.middle-click-pastes", "terminal.paste-warning"],
    ),
    (Section::Mouse, "Focus", &["terminal.focus-follows-mouse"]),
    (
        Section::Scrolling,
        "History",
        &["terminal.scrollback-lines"],
    ),
    (
        Section::Scrolling,
        "Wheel",
        &[
            "terminal.wheel-lines",
            "terminal.smooth-scrolling",
            "terminal.ctrl-wheel-zooms",
        ],
    ),
    (Section::Scrolling, "Scroll bar", &["terminal.scrollbar"]),
    (
        Section::Scrolling,
        "While reading",
        &["terminal.new-lines", "terminal.command-in-sight"],
    ),
    (
        Section::Shell,
        "Programs",
        &[
            "terminal.shell",
            "terminal.editor",
            "terminal.obeys-programs-inside",
        ],
    ),
    (
        Section::Shell,
        "Prompts",
        &[
            "terminal.shell-marks",
            "terminal.command-marks",
            "terminal.password-prompt",
        ],
    ),
    (Section::Shell, "Typing", &["terminal.ctrl-deletes-words"]),
    (Section::Shell, "Sent by chords", &[SENT]),
    (Section::Shell, "Hosts", &[HOSTS]),
    (Section::Shell, "Labels", &[LABELS]),
    (
        Section::Shell,
        "Progress",
        &[
            "terminal.progress-bar",
            "terminal.notify-after",
            "terminal.bell",
        ],
    ),
    (
        Section::Window,
        "New windows",
        &[
            "window.start",
            "window.columns",
            "window.lines",
            "window.restore",
        ],
    ),
    (
        Section::Window,
        "Closing",
        &["terminal.asks-before-closing"],
    ),
    (Section::Window, "Graphics", &["window.gpu"]),
];

#[derive(Clone, Debug, PartialEq)]
pub enum Control {
    Switch {
        is_on: bool,
        turned: Said,
    },
    Choice(Vec<(&'static str, Said)>, usize),
    Number {
        value: f64,
        least: f64,
        most: f64,
        step: f64,
        unit: &'static str,
        is_whole: bool,
        is_slid: bool,
        is_by_ratio: bool,
    },
    Pick(Vec<String>, String),
    Text(String, &'static str),
    Chords(Vec<Strokes>),
    Button(&'static str),
    Remove,
    Themes(Vec<usize>),
    Items(Vec<(MenuItem, bool)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub section: Section,
    pub group: &'static str,
    pub key: String,
    pub label: Cow<'static, str>,
    pub about: Cow<'static, str>,
    pub control: Control,
    pub needs: Option<&'static str>,
    pub is_said: bool,
    pub unless_said: String,
}

impl Control {
    fn switch(is_on: bool) -> Self {
        Self::Switch {
            is_on,
            turned: Said::Yes(!is_on),
        }
    }

    pub fn shown(&self) -> String {
        match self {
            Self::Switch { is_on, .. } => if *is_on { "on" } else { "off" }.to_owned(),
            Self::Choice(options, chosen) => options[*chosen].0.to_lowercase(),
            Self::Pick(_, chosen) => chosen.clone(),
            Self::Text(text, unless_said) if text.is_empty() => (*unless_said).to_owned(),
            Self::Text(text, _) => text.clone(),
            Self::Themes(_) => String::new(),
            Self::Button(name) => (*name).to_owned(),
            Self::Remove => REMOVE.to_owned(),

            Self::Items(items) => {
                let shown = items.iter().filter(|(_, is_shown)| *is_shown).count();

                format!("{shown} of {}", items.len())
            }

            Self::Number { value, unit, .. } => match *unit {
                "%" => format!("{:.0} %", value * 100.0),
                "s" if *value == 0.0 => "never".to_owned(),
                "" => grouped(*value),
                unit => format!("{value} {unit}"),
            },

            Self::Chords(chords) => {
                if chords.is_empty() {
                    "none".to_owned()
                } else {
                    chords
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<String>>()
                        .join("  ")
                }
            }
        }
    }

    pub fn names(&self) -> Vec<&'static str> {
        match self {
            Self::Choice(options, _) => options.iter().map(|(name, _)| *name).collect(),
            Self::Items(_) => PRESETS.to_vec(),
            _ => Vec::new(),
        }
    }

    pub fn chosen(&self) -> Option<usize> {
        match self {
            Self::Choice(_, chosen) => Some(*chosen),
            Self::Items(items) => match hidden(items) {
                hidden if hidden.is_empty() => Some(0),
                hidden if hidden == Menu::LEFT_OUT_OF_A_SHORT_ONE => Some(1),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn said_by(&self, option: usize) -> Option<Said> {
        if self.chosen() == Some(option) {
            return None;
        }

        match self {
            Self::Choice(options, _) => options.get(option).map(|(_, said)| said.clone()),
            Self::Items(_) if option == 0 => Some(Said::AsMade),
            Self::Items(_) => Some(said_of(Menu::LEFT_OUT_OF_A_SHORT_ONE)),
            _ => None,
        }
    }

    pub fn turned_at(&self, place: usize) -> Option<Said> {
        let Self::Items(items) = self else {
            return None;
        };
        let mut items = items.clone();

        let (_, is_shown) = items.get_mut(place)?;

        *is_shown = !*is_shown;
        Some(said_of(&hidden(&items)))
    }

    pub fn value(&self) -> Option<f64> {
        match self {
            Self::Number { value, .. } => Some(*value),
            _ => None,
        }
    }

    pub fn at_the_value(&self, value: f64) -> Self {
        match self {
            Self::Number {
                least,
                most,
                step,
                unit,
                is_whole,
                is_slid,
                is_by_ratio,
                ..
            } => Self::Number {
                value,
                least: *least,
                most: *most,
                step: *step,
                unit,
                is_whole: *is_whole,
                is_slid: *is_slid,
                is_by_ratio: *is_by_ratio,
            },

            other => other.clone(),
        }
    }

    pub fn written(&self) -> String {
        match self {
            Self::Number {
                value, unit: "%", ..
            } => format!("{:.0}", value * 100.0),
            Self::Number { value, .. } => value.to_string(),
            _ => String::new(),
        }
    }

    pub fn read(&self, written: &str) -> Option<f64> {
        let Self::Number {
            least,
            most,
            unit,
            is_whole,
            ..
        } = self
        else {
            return None;
        };
        let bare: String = written
            .trim()
            .trim_end_matches(unit)
            .chars()
            .filter(|letter| !letter.is_whitespace())
            .map(|letter| if letter == ',' { '.' } else { letter })
            .collect();

        let number = bare
            .parse::<f64>()
            .ok()
            .filter(|number| number.is_finite())?;
        let value = if *unit == "%" { number / 100.0 } else { number };
        let value = value.clamp(*least, *most);

        Some(if *is_whole { value.round() } else { value })
    }

    pub fn said(&self) -> Option<Said> {
        match self {
            Self::Number {
                value, is_whole, ..
            } => Some(number(*value, *is_whole)),
            _ => None,
        }
    }

    pub fn stepped(&self, by: f64) -> Option<Said> {
        match self {
            Self::Number {
                value,
                least,
                most,
                step,
                is_whole,
                ..
            } => {
                let next = (((value + by * step) / step).round() * step)
                    .clamp(least.min(*value), most.max(*value));

                Some(number(next, *is_whole))
            }

            Self::Switch { turned, .. } => Some(turned.clone()),

            Self::Choice(options, chosen) => {
                let next = one_beside(*chosen, options.len(), by);

                (next != *chosen).then(|| options[next].1.clone())
            }

            _ => None,
        }
    }

    pub fn at_a_share(&self, share: f64) -> Option<Said> {
        let Self::Number {
            value,
            least,
            most,
            step,
            is_whole,
            is_by_ratio,
            ..
        } = self
        else {
            return None;
        };

        let share = share.clamp(0.0, 1.0);
        let wanted = if *is_by_ratio {
            least * (most / least).powf(share)
        } else {
            least + (most - least) * share
        };
        let next = ((wanted / step).round() * step).clamp(*least, *most);

        ((next - value).abs() > step / 2.0).then(|| number(next, *is_whole))
    }

    pub fn share(&self) -> f32 {
        match self {
            Self::Number {
                value,
                least,
                most,
                is_by_ratio,
                ..
            } => {
                let share = if *is_by_ratio {
                    (value / least).ln() / (most / least).ln()
                } else {
                    (value - least) / (most - least)
                };

                share.clamp(0.0, 1.0) as f32
            }

            _ => 0.0,
        }
    }
}

impl Field {
    pub fn is_listed_in(&self, shown: Shown) -> bool {
        self.key == FAMILY && shown != Shown::Changed
    }

    pub fn answers_to(&self, words: &str) -> bool {
        let options = match &self.control {
            Control::Choice(options, _) => options
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<&str>>()
                .join(" "),
            Control::Chords(_) => self.control.shown(),
            Control::Items(items) => items
                .iter()
                .map(|(item, _)| item.label())
                .collect::<Vec<&str>>()
                .join(" "),
            _ => String::new(),
        };
        let all = format!(
            "{} {} {} {} {} {options}",
            self.label,
            self.about,
            self.key,
            self.section.name(),
            self.group
        )
        .to_lowercase();

        words
            .to_lowercase()
            .split_whitespace()
            .all(|word| all.contains(word))
    }

    pub fn is_struck_by(&self, chord: Chord) -> bool {
        matches!(&self.control, Control::Chords(bound) if bound.iter().any(|strokes| strokes.first() == chord))
    }
}

fn hidden(items: &[(MenuItem, bool)]) -> Vec<MenuItem> {
    items
        .iter()
        .filter(|(_, is_shown)| !is_shown)
        .map(|(item, _)| *item)
        .collect()
}

fn said_of(hidden: &[MenuItem]) -> Said {
    if hidden.is_empty() {
        return Said::AsMade;
    }

    Said::Several(hidden.iter().map(|item| item.name().to_owned()).collect())
}

fn one_beside(place: usize, count: usize, by: f64) -> usize {
    if by > 0.0 {
        (place + 1).min(count - 1)
    } else {
        place.saturating_sub(1)
    }
}

fn number(value: f64, is_whole: bool) -> Said {
    if is_whole {
        Said::Number(value as i64)
    } else {
        Said::Fraction((value * 100.0).round() / 100.0)
    }
}

fn hundredths(share: f32) -> f64 {
    (f64::from(share) * 100.0).round() / 100.0
}

fn grouped(value: f64) -> String {
    let whole = value as u64;

    if whole < 10_000 {
        return value.to_string();
    }

    let digits = whole.to_string();
    let mut grouped = String::new();

    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            grouped.push(' ');
        }

        grouped.push(digit);
    }

    grouped
}

pub fn all(told: &Told<'_>) -> Vec<Field> {
    let mut made: Vec<Field> = [
        appearance(told),
        font(told),
        cursor(told.config),
        window(told.config),
        terminal(told.config),
        menu(told.config),
        sent(told.config),
        hosts(told.config),
        labels(told.config),
    ]
    .concat();

    let mut placed = Vec::with_capacity(made.len() + Action::ALL.len());

    for (section, group, wanted) in PLACES {
        for wanted in *wanted {
            placed.extend(
                made.extract_if(.., |field| is_at(&field.key, wanted))
                    .map(|field| Field {
                        section: *section,
                        group,
                        ..field
                    }),
            );
        }
    }

    placed.extend(keys(told.config));
    marked_where_held(placed, told.held)
}

pub fn of(section: Section, told: &Told<'_>) -> Vec<Field> {
    if section == Section::Keys {
        return marked_where_held(keys(told.config), told.held);
    }

    let mut fields = all(told);

    fields.retain(|field| field.section == section);
    fields
}

fn marked_where_held(mut fields: Vec<Field>, held: &[String]) -> Vec<Field> {
    for field in &mut fields {
        let is_held = held.iter().any(|held| {
            let (longer, shorter) = if held.len() > field.key.len() {
                (held, &field.key)
            } else {
                (&field.key, held)
            };

            longer
                .strip_prefix(shorter.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        });

        if is_held {
            field.needs = Some(SAID_ON_THE_COMMAND_LINE);
        }
    }

    fields
}

pub fn kinds_of_themes(chosen: usize) -> Field {
    let kinds = |chosen| {
        Control::Choice(
            KINDS.iter().map(|name| (*name, Said::AsMade)).collect(),
            chosen,
        )
    };

    Field {
        section: Section::Appearance,
        group: PLACES[0].1,
        is_said: false,
        ..field(
            KIND,
            "Show",
            "The dark ones, the light ones or all",
            (kinds(chosen), kinds(0)),
        )
    }
}

pub fn the_file(has_changes: bool) -> Field {
    let about = if has_changes {
        "Everything above is written there"
    } else {
        "Nothing is changed yet; what you change is written there"
    };

    Field {
        group: THE_FILE,
        ..field(
            FILE,
            THE_FILE,
            about,
            (Control::Button("Open"), Control::Button("Open")),
        )
    }
}

pub fn changed(told: &Told<'_>) -> Vec<Field> {
    let mut fields = all(told);

    fields.retain(|field| {
        field.is_said && !(field.key == THEME && matches!(field.control, Control::Switch { .. }))
    });
    fields
}

pub fn groups_of(section: Section) -> Vec<&'static str> {
    if section == Section::Keys {
        return GROUPS.to_vec();
    }

    PLACES
        .iter()
        .filter(|(placed, ..)| *placed == section)
        .map(|(_, group, _)| *group)
        .collect()
}

fn field(
    key: &str,
    label: &'static str,
    about: &'static str,
    (control, made): (Control, Control),
) -> Field {
    Field {
        section: Section::default(),
        group: "",
        needs: None,
        key: key.to_owned(),
        label: label.into(),
        about: about.into(),
        is_said: control != made,
        unless_said: made.shown(),
        control,
    }
}

fn appearance(told: &Told<'_>) -> Vec<Field> {
    let config = told.config;
    let made = Config::default();
    let follows = config.theme.follows_the_desktop();

    let turned = if follows {
        Said::Text(config.theme.named(told.is_dark).to_owned())
    } else {
        Said::Themes {
            dark: suited(&config.theme, true, told),
            light: suited(&config.theme, false, told),
        }
    };
    let follow = Control::Switch {
        is_on: follows,
        turned,
    };
    let opacity = |config: &Config| Control::Number {
        value: hundredths(config.window.opacity.of_one()),
        least: hundredths(Opacity::LEAST),
        most: hundredths(Opacity::MOST),
        step: 0.05,
        unit: "%",
        is_whole: false,
        is_slid: true,
        is_by_ratio: false,
    };
    let themes = Control::Themes((0..told.themes.len()).collect());
    let dimming = |config: &Config| Control::Number {
        value: hundredths(config.window.dim_panes.share()),
        least: 0.0,
        most: hundredths(Dimming::MOST),
        step: 0.05,
        unit: "%",
        is_whole: false,
        is_slid: true,
        is_by_ratio: false,
    };

    vec![
        Field {
            unless_said: "off".to_owned(),
            is_said: follows,
            ..field(
                "theme",
                "Follow the desktop",
                FOLLOWS,
                (follow.clone(), follow),
            )
        },
        field(
            "window.opacity",
            "Opacity",
            "How solid the window is",
            (opacity(config), opacity(&made)),
        ),
        Field {
            needs: (config.window.opacity.of_one() >= 1.0)
                .then_some("Needs an opacity below 100 %"),
            ..field(
                "window.blur",
                "Blur",
                "Soften what is behind a see-through window, where the compositor can",
                (
                    Control::switch(config.window.blur),
                    Control::switch(made.window.blur),
                ),
            )
        },
        field(
            "window.dim-panes",
            "Dim the other panes",
            "How far those without the keys step back",
            (dimming(config), dimming(&made)),
        ),
        Field {
            unless_said: vibeterm_theme::DEFAULT.to_owned(),
            is_said: config.theme != made.theme,
            ..field(
                "theme",
                "Theme",
                "A click wears it; Ctrl+C copies one to change it",
                (themes.clone(), themes),
            )
        },
    ]
}

fn font(told: &Told<'_>) -> Vec<Field> {
    let config = told.config;
    let made = Config::default();
    let family = |config: &Config| {
        Control::Pick(
            told.families.to_vec(),
            config
                .font
                .family
                .clone()
                .unwrap_or_else(|| "The desktop's".to_owned()),
        )
    };
    let interface = |config: &Config| {
        Control::Pick(
            told.interface_families.to_vec(),
            config
                .font
                .interface
                .clone()
                .unwrap_or_else(|| "Inter".to_owned()),
        )
    };
    let as_the_family = |chosen: &Option<String>| {
        Control::Pick(
            told.families.to_vec(),
            chosen.clone().unwrap_or_else(|| "As the family".to_owned()),
        )
    };
    let weight = |weight: Thickness| {
        counted(
            f64::from(weight.weight()),
            f64::from(Thickness::LEAST),
            f64::from(Thickness::MOST),
            50.0,
            "",
        )
    };
    let features =
        |config: &Config| Control::Text(config.font.features.clone().into(), "The font's own");
    let fallback =
        |config: &Config| Control::Text(config.font.fallback.clone().into(), "The desktop's");
    let size = |config: &Config| Control::Number {
        value: f64::from(config.font.size.points()),
        least: f64::from(FontSize::LEAST),
        most: f64::from(FontSize::MOST),
        step: 0.5,
        unit: "pt",
        is_whole: false,
        is_slid: true,
        is_by_ratio: true,
    };
    let hinting = |config: &Config| {
        named(
            &["Desktop", "None", "Slight", "Full", "Strong"],
            match config.font.hinting {
                Hinting::Desktop => 0,
                Hinting::None => 1,
                Hinting::Slight => 2,
                Hinting::Full => 3,
                Hinting::Strong => 4,
            },
        )
    };

    vec![
        field(
            "font.size",
            "Size",
            "In points",
            (size(config), size(&made)),
        ),
        field(
            "font.letter-spacing",
            "Letter spacing",
            "Added between two letters",
            (
                spacing(config.font.letter_spacing),
                spacing(made.font.letter_spacing),
            ),
        ),
        field(
            "font.line-spacing",
            "Line spacing",
            "Added between two lines",
            (
                spacing(config.font.line_spacing),
                spacing(made.font.line_spacing),
            ),
        ),
        field(
            "font.ligatures",
            "Ligatures",
            "Join signs such as -> where the font can",
            (
                Control::switch(config.font.ligatures),
                Control::switch(made.font.ligatures),
            ),
        ),
        field(
            "font.features",
            "Features",
            "Of the font, such as zero, ss01 or -calt",
            (features(config), features(&made)),
        ),
        field(
            "font.weight",
            "Weight",
            "400 is regular, less is lighter",
            (weight(config.font.weight), weight(made.font.weight)),
        ),
        field(
            "font.bold-weight",
            "Bold weight",
            "Of what a program writes bold",
            (
                weight(config.font.bold_weight),
                weight(made.font.bold_weight),
            ),
        ),
        field(
            "font.bold",
            "Bold",
            "Another family for bold text",
            (as_the_family(&config.font.bold), as_the_family(&None)),
        ),
        field(
            "font.italic",
            "Italic",
            "Another family for italic text",
            (as_the_family(&config.font.italic), as_the_family(&None)),
        ),
        field(
            "font.bold-italic",
            "Bold italic",
            "Another family for both at once",
            (
                as_the_family(&config.font.bold_italic),
                as_the_family(&None),
            ),
        ),
        field(
            "font.fallback",
            "Fallback",
            "Families tried first for what the font lacks",
            (fallback(config), fallback(&made)),
        ),
        field(
            "font.hinting",
            "Hinting",
            "Fit to pixels",
            (hinting(config), hinting(&made)),
        ),
        field(
            "font.interface",
            "Interface font",
            "The font of tabs and settings",
            (interface(config), interface(&made)),
        ),
        field(
            "font.family",
            "Family",
            "The font of the terminal",
            (family(config), family(&made)),
        ),
    ]
}

fn cursor(config: &Config) -> Vec<Field> {
    let made = Config::default();
    let shape = |config: &Config| {
        named(
            &["Block", "Beam", "Underline"],
            match config.cursor.shape {
                CursorShape::Block => 0,
                CursorShape::Beam => 1,
                CursorShape::Underline => 2,
            },
        )
    };
    let motion = |config: &Config| {
        named(
            &["None", "Glide", "Trail"],
            match config.cursor.motion {
                CursorMotion::None => 0,
                CursorMotion::Glide => 1,
                CursorMotion::Trail => 2,
            },
        )
    };
    let speed = |config: &Config| {
        named(
            &["Slow", "Normal", "Fast", "Fastest"],
            match config.cursor.speed {
                CursorSpeed::Slow => 0,
                CursorSpeed::Normal => 1,
                CursorSpeed::Fast => 2,
                CursorSpeed::Fastest => 3,
            },
        )
    };

    vec![
        field(
            "cursor.shape",
            "Shape",
            "Until a program chooses another",
            (shape(config), shape(&made)),
        ),
        field(
            "cursor.blink",
            "Blink",
            "It stops after a while without a key",
            (
                Control::switch(config.cursor.blink),
                Control::switch(made.cursor.blink),
            ),
        ),
        field(
            "cursor.motion",
            "Motion",
            "How it gets to where it goes",
            (motion(config), motion(&made)),
        ),
        Field {
            needs: (config.cursor.motion == CursorMotion::None).then_some("Needs a motion"),
            ..field(
                "cursor.speed",
                "Speed",
                "How fast it glides or draws its trail in",
                (speed(config), speed(&made)),
            )
        },
    ]
}

fn window(config: &Config) -> Vec<Field> {
    let made = Config::default();
    let padding = |config: &Config| {
        counted(
            f64::from(config.window.padding),
            0.0,
            f64::from(u16::MAX),
            1.0,
            "px",
        )
    };
    let gpu = |config: &Config| {
        Control::Text(
            config.window.gpu.clone().unwrap_or_default(),
            "The compositor's",
        )
    };

    let tabs = |config: &Config| {
        named(
            &["Filled", "Lines"],
            match config.window.tabs {
                TabStyle::Filled => 0,
                TabStyle::Lines => 1,
            },
        )
    };
    let tab_strip = |config: &Config| {
        named(
            &["Always", "Several"],
            match config.window.tab_strip {
                TabStripShown::Always => 0,
                TabStripShown::Several => 1,
            },
        )
    };
    let start = |config: &Config| {
        Control::Choice(
            vec![
                ("Window", Said::Text("window".to_owned())),
                ("Maximized", Said::Text("maximized".to_owned())),
                ("Full screen", Said::Text("full-screen".to_owned())),
            ],
            match config.window.start {
                Start::Window => 0,
                Start::Maximized => 1,
                Start::FullScreen => 2,
            },
        )
    };
    let tabs_at = |config: &Config| {
        named(
            &["Top", "Bottom"],
            match config.window.tabs_at {
                TabsAt::Top => 0,
                TabsAt::Bottom => 1,
            },
        )
    };

    vec![
        field(
            "window.columns",
            "Columns",
            "The width of a new window",
            (length(config.window.columns), length(made.window.columns)),
        ),
        field(
            "window.lines",
            "Lines",
            "The height of a new window",
            (length(config.window.lines), length(made.window.lines)),
        ),
        field(
            "window.padding",
            "Padding",
            "The room around the text",
            (padding(config), padding(&made)),
        ),
        field(
            "window.start",
            "Start as",
            "How a new window begins, unless it is restored or torn off",
            (start(config), start(&made)),
        ),
        field(
            "window.restore",
            "Restore windows",
            "Bring back windows, tabs, splits and folders at the next start",
            (
                Control::switch(config.window.restore),
                Control::switch(made.window.restore),
            ),
        ),
        field(
            "window.tabs",
            "Tab style",
            "The tabs you are not on: each on a background, or parted by lines",
            (tabs(config), tabs(&made)),
        ),
        field(
            "window.tab-strip",
            "Tab strip",
            "Several: only with two tabs, and else no window buttons or bar to move by",
            (tab_strip(config), tab_strip(&made)),
        ),
        field(
            "window.tabs-at",
            "Tabs at",
            "The edge the tabs and the window buttons stand at",
            (tabs_at(config), tabs_at(&made)),
        ),
        field(
            "window.host-colours",
            "Colour tabs by host",
            "Each host ssh or a container leads to has its name and a colour",
            (
                Control::switch(config.window.host_colours),
                Control::switch(made.window.host_colours),
            ),
        ),
        field(
            "window.gpu",
            "GPU",
            "Part of its name; the next window uses it",
            (gpu(config), gpu(&made)),
        ),
    ]
}

fn terminal(config: &Config) -> Vec<Field> {
    let made = Config::default();
    let shell = |config: &Config| {
        Control::Text(
            config
                .terminal
                .shell
                .as_ref()
                .map(|shell| shell.display().to_string())
                .unwrap_or_default(),
            "Your login shell",
        )
    };
    let switches = |of: fn(&Config) -> bool| {
        (
            Control::switch(of(config)),
            Control::switch(of(&Config::default())),
        )
    };
    let editor = |config: &Config| {
        Control::Text(
            config.terminal.editor.clone().unwrap_or_default(),
            "$VISUAL or $EDITOR",
        )
    };
    let warning = |config: &Config| {
        named(
            &["Never", "Risky", "Lines"],
            match config.terminal.paste_warning {
                PasteWarning::Never => 0,
                PasteWarning::Risky => 1,
                PasteWarning::Lines => 2,
            },
        )
    };
    let right_click = |config: &Config| {
        named(
            &["Menu", "Extend", "Paste"],
            match config.terminal.right_click {
                RightClick::Menu => 0,
                RightClick::Extend => 1,
                RightClick::Paste => 2,
            },
        )
    };
    let bell = |config: &Config| {
        named(
            &["Flash", "Sound", "Both", "None"],
            match config.terminal.bell {
                Bell::Flash => 0,
                Bell::Sound => 1,
                Bell::Both => 2,
                Bell::None => 3,
            },
        )
    };
    let scrollbar = |config: &Config| {
        named(
            &["Auto-hide", "Always", "Never"],
            match config.terminal.scrollbar {
                ScrollbarShown::AutoHide => 0,
                ScrollbarShown::Always => 1,
                ScrollbarShown::Never => 2,
            },
        )
    };
    let web_search =
        |config: &Config| Control::Text(config.terminal.web_search.clone(), "No web search");
    let word_breaks =
        |config: &Config| Control::Text(config.terminal.word_breaks.clone(), "Only white space");
    let kept = |config: &Config| {
        counted(
            config.terminal.scrollback_lines as f64,
            0.0,
            usize::MAX as f64,
            1000.0,
            "",
        )
    };
    let wheel = |config: &Config| {
        counted(
            f64::from(config.terminal.wheel_lines.a_notch()),
            f64::from(WheelLines::LEAST),
            f64::from(WheelLines::MOST),
            1.0,
            "",
        )
    };
    let after = |config: &Config| {
        counted(
            f64::from(config.terminal.notify_after),
            0.0,
            f64::from(u32::MAX),
            5.0,
            "s",
        )
    };

    vec![
        field(
            "terminal.shell",
            "Shell",
            "What a new tab runs",
            (shell(config), shell(&made)),
        ),
        field(
            "terminal.editor",
            "Editor",
            "Opens a path pressed with Ctrl, at its line",
            (editor(config), editor(&made)),
        ),
        field(
            "terminal.scrollback-lines",
            "Scrollback",
            "Lines kept once they leave the screen",
            (kept(config), kept(&made)),
        ),
        field(
            "terminal.scrollbar",
            "Scroll bar",
            "Seen while scrolling and under the pointer, always, or never",
            (scrollbar(config), scrollbar(&made)),
        ),
        field(
            "terminal.copy-on-select",
            "Copy on select",
            "To the clipboard, not only the selection",
            switches(|config| config.terminal.copy_on_select),
        ),
        field(
            WORD_BREAKS,
            "Word breaks",
            "Letters that end a word on a double click, beside white space",
            (word_breaks(config), word_breaks(&made)),
        ),
        field(
            "terminal.focus-follows-mouse",
            "Focus follows the pointer",
            "The pane under the pointer takes the keys",
            switches(|config| config.terminal.focus_follows_mouse),
        ),
        field(
            "terminal.middle-click-pastes",
            "Middle click pastes",
            "From the primary selection on the terminal",
            switches(|config| config.terminal.middle_click_pastes),
        ),
        field(
            "terminal.right-click",
            "Right click",
            "A menu, the selection up to there, or copy and paste",
            (right_click(config), right_click(&made)),
        ),
        Field {
            needs: (!config.menu.offers(MenuItem::LookUp))
                .then_some("The menu does not offer to look anything up"),
            ..field(
                "terminal.web-search",
                "Web search",
                "Where the menu looks up a selection, put in place of {}",
                (web_search(config), web_search(&made)),
            )
        },
        field(
            "terminal.asks-before-closing",
            "Ask before closing",
            "Where something still runs",
            switches(|config| config.terminal.asks_before_closing),
        ),
        field(
            "terminal.paste-warning",
            "Warn before pasting",
            "What would run at once, or any several lines",
            (warning(config), warning(&made)),
        ),
        field(
            "terminal.click-moves-cursor",
            "Click moves the cursor",
            "In the line typed at a prompt",
            switches(|config| config.terminal.click_moves_cursor),
        ),
        field(
            "terminal.ctrl-deletes-words",
            "Ctrl deletes words",
            "With Backspace and Delete, a piece of a path at a time",
            switches(|config| config.terminal.ctrl_deletes_words),
        ),
        field(
            "terminal.password-prompt",
            "Password prompt",
            "Draw sudo's with a lock and a dot a letter",
            switches(|config| config.terminal.password_prompt),
        ),
        field(
            "terminal.smooth-scrolling",
            "Smooth scrolling",
            "Follow the wheel between lines",
            switches(|config| config.terminal.smooth_scrolling),
        ),
        field(
            "terminal.wheel-lines",
            "Wheel lines",
            "Moved for each notch",
            (wheel(config), wheel(&made)),
        ),
        field(
            "terminal.ctrl-wheel-zooms",
            "Zoom with Ctrl",
            "Ctrl and the wheel make the text larger or smaller",
            switches(|config| config.terminal.ctrl_wheel_zooms),
        ),
        field(
            "terminal.new-lines",
            "Tell of new lines",
            "Count what was written since you scrolled back",
            switches(|config| config.terminal.new_lines),
        ),
        field(
            "terminal.command-in-sight",
            "Keep the command in sight",
            "Over its output, where that is longer than the screen",
            switches(|config| config.terminal.command_in_sight),
        ),
        field(
            "terminal.progress-bar",
            "Progress in the corner",
            "While a program works without telling a percent",
            switches(|config| config.terminal.progress_bar),
        ),
        field(
            "terminal.command-marks",
            "Command marks",
            "Beside a prompt, how its command went",
            switches(|config| config.terminal.command_marks),
        ),
        field(
            "terminal.shell-marks",
            "Shell marks",
            "Teach bash and zsh to say where prompts are",
            switches(|config| config.terminal.shell_marks),
        ),
        field(
            "terminal.notify-after",
            "Notify after",
            "When a command took at least this long",
            (after(config), after(&made)),
        ),
        field(
            "terminal.bell",
            "Bell",
            "A flash of the pane, the desktop's sound, both, or nothing",
            (bell(config), bell(&made)),
        ),
        field(
            "terminal.obeys-programs-inside",
            "Obey programs inside",
            "Let programs inside a pane list tabs, open and split panes, move focus and send text",
            switches(|config| config.terminal.obeys_programs_inside),
        ),
    ]
}

fn menu(config: &Config) -> Vec<Field> {
    let made = Config::default();
    let items = |config: &Config| {
        Control::Items(
            MenuItem::ALL
                .iter()
                .map(|item| (*item, config.menu.offers(*item)))
                .collect(),
        )
    };

    vec![field(
        "menu.hides",
        "What the menu offers",
        "Each only where it can be done",
        (items(config), items(&made)),
    )]
}

fn is_at(key: &str, place: &str) -> bool {
    key.strip_prefix(place)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(".\""))
}

fn entry(table: &str, name: &str, about: String) -> Field {
    Field {
        key: Change::removing_an_entry(table, name).key,
        label: name.to_owned().into(),
        about: about.into(),
        control: Control::Remove,
        is_said: true,
        ..field(table, "", "", (Control::Remove, Control::Remove))
    }
}

fn more_in_the_file(table: &str) -> Field {
    field(
        table,
        "Add or change",
        "Each is written in the settings file",
        (Control::Button("Open"), Control::Button("Open")),
    )
}

fn sent(config: &Config) -> Vec<Field> {
    config
        .send
        .iter()
        .map(|(chord, text)| {
            let about = format!("Sends {}", written_out(text));

            entry(SENT, &chord.to_string(), about)
        })
        .chain(iter::once(more_in_the_file(SENT)))
        .collect()
}

fn hosts(config: &Config) -> Vec<Field> {
    config
        .hosts
        .iter()
        .map(|(pattern, rule)| entry(HOSTS, pattern, told_of(rule)))
        .chain(iter::once(more_in_the_file(HOSTS)))
        .collect()
}

fn labels(config: &Config) -> Vec<Field> {
    config
        .labels
        .iter()
        .map(|(name, said)| {
            let pattern = written_out(said.pattern());
            let about = match said.address() {
                Some(address) => format!("{pattern} opens {}", written_out(address)),
                None => pattern,
            };

            entry(LABELS, name, about)
        })
        .chain(iter::once(more_in_the_file(LABELS)))
        .collect()
}

fn written_out(text: &str) -> String {
    text.chars()
        .map(|letter| {
            if letter.is_control() {
                letter.escape_default().to_string()
            } else {
                letter.to_string()
            }
        })
        .collect()
}

fn told_of(rule: HostRule) -> String {
    let colour = rule.colour.map_or("colour by its name", HostColour::name);
    let production = rule.production.map(|is_production| {
        if is_production {
            "production"
        } else {
            "not production"
        }
    });

    iter::once(colour)
        .chain(production)
        .collect::<Vec<&str>>()
        .join(", ")
}

fn keys(config: &Config) -> Vec<Field> {
    let made = Config::default();

    let mut fields: Vec<Field> = Action::ALL
        .iter()
        .map(|action| Field {
            section: Section::Keys,
            group: group_of(*action),
            is_said: config.keys.is_said(*action),
            ..field(
                &format!("keys.{}", action.name()),
                action.about(),
                TO_BIND,
                (
                    Control::Chords(config.keys.of(*action)),
                    Control::Chords(made.keys.of(*action)),
                ),
            )
        })
        .collect();

    fields.sort_by_key(|field| GROUPS.iter().position(|group| *group == field.group));
    fields
}

pub const GROUPS: [&str; 5] = [
    "Tabs",
    "Panes",
    "Scrollback",
    "Clipboard",
    "Window and text",
];

const fn group_of(action: Action) -> &'static str {
    match action {
        Action::OpenTab
        | Action::TabLikeThis
        | Action::CloseTab
        | Action::NextTab
        | Action::PreviousTab
        | Action::FormerTab
        | Action::MoveTabRight
        | Action::MoveTabLeft
        | Action::TabOne
        | Action::TabTwo
        | Action::TabThree
        | Action::TabFour
        | Action::TabFive
        | Action::TabSix
        | Action::TabSeven
        | Action::TabEight
        | Action::LastTab
        | Action::WaitingTab
        | Action::NameTab
        | Action::UndoClose
        | Action::SaveLayout
        | Action::SftpThere
        | Action::TabThere => GROUPS[0],

        Action::SplitRight
        | Action::SplitDown
        | Action::SplitThere
        | Action::PaneLeft
        | Action::PaneRight
        | Action::PaneUp
        | Action::PaneDown
        | Action::SwapLeft
        | Action::SwapRight
        | Action::SwapUp
        | Action::SwapDown
        | Action::GrowLeft
        | Action::GrowRight
        | Action::GrowUp
        | Action::GrowDown
        | Action::EvenOut
        | Action::FillTheTab
        | Action::PaneToTab
        | Action::TypeInAll => GROUPS[1],

        Action::Search
        | Action::SearchTabs
        | Action::ScrollUp
        | Action::ScrollDown
        | Action::ScrollPageUp
        | Action::ScrollPageDown
        | Action::ScrollToTheTop
        | Action::ScrollToTheBottom
        | Action::PreviousPrompt
        | Action::NextPrompt
        | Action::CopyOutput
        | Action::SelectOutput
        | Action::EditScrollback
        | Action::EditOutput
        | Action::ClearScrollback => GROUPS[2],

        Action::Copy
        | Action::Paste
        | Action::PasteSelection
        | Action::SelectAll
        | Action::SelectByKeys
        | Action::OpenByLetters
        | Action::CopyByLetters
        | Action::TypeByLetters => GROUPS[3],

        _ => GROUPS[4],
    }
}

fn named(names: &[&'static str], chosen: usize) -> Control {
    Control::Choice(
        names
            .iter()
            .map(|name| (*name, Said::Text(name.to_lowercase())))
            .collect(),
        chosen,
    )
}

fn counted(value: f64, least: f64, most: f64, step: f64, unit: &'static str) -> Control {
    Control::Number {
        value,
        least,
        most,
        step,
        unit,
        is_whole: true,
        is_slid: false,
        is_by_ratio: false,
    }
}

fn spacing(spacing: Spacing) -> Control {
    counted(
        f64::from(spacing.pixels()),
        f64::from(Spacing::LEAST),
        f64::from(Spacing::MOST),
        1.0,
        "px",
    )
}

fn length(length: Length) -> Control {
    counted(
        f64::from(length.cells().get()),
        f64::from(Length::LEAST),
        f64::from(Length::MOST),
        1.0,
        "",
    )
}

pub fn is_of(theme: &Theme, is_dark: bool) -> bool {
    (theme.appearance == Appearance::Dark) == is_dark
}

fn suited(themes: &Themes, is_dark: bool, told: &Told<'_>) -> String {
    let name = themes.named(is_dark);
    let is_suited = |name: &str| {
        told.themes
            .iter()
            .any(|(known, theme)| known == name && is_of(theme, is_dark))
    };

    if is_suited(name) {
        return name.to_owned();
    }

    let family = name.trim_end_matches("-light").trim_end_matches("-dark");
    let siblings = if is_dark {
        [
            format!("{family}-dark"),
            family.to_owned(),
            "vibe-dark".to_owned(),
        ]
    } else {
        [
            format!("{family}-light"),
            family.to_owned(),
            "vibe-light".to_owned(),
        ]
    };

    siblings
        .into_iter()
        .find(|sibling| is_suited(sibling))
        .or_else(|| {
            told.themes
                .iter()
                .find(|(_, theme)| is_of(theme, is_dark))
                .map(|(known, _)| known.clone())
        })
        .unwrap_or_else(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::grouped;

    #[test]
    fn a_large_number_is_read_by_its_thousands() {
        assert_eq!(grouped(10_000.0), "10 000");
        assert_eq!(grouped(100_000.0), "100 000");
        assert_eq!(grouped(3.0), "3");
        assert_eq!(grouped(9999.0), "9999");
        assert_eq!(grouped(12_345_678.0), "12 345 678");
    }
}
