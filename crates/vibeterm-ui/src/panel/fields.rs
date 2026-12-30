use vibeterm_config::{
    Action, Chord, Config, CursorMotion, CursorShape, CursorSpeed, Hinting, Length, PasteWarning,
    RightClick, Said, ScrollbarShown, Spacing, Themes, Thickness, WheelLines,
};
use vibeterm_theme::{Appearance, Theme};

use super::{Section, Told};

const FOLLOWS: &str = "One theme by day and one by night";
const TO_BIND: &str = "Enter, then the keys; Backspace for none";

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
    },
    Pick(Vec<String>, String),
    Text(String, &'static str),
    Chords(Vec<Chord>),
    Themes(Vec<usize>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub section: Section,
    pub group: &'static str,
    pub key: String,
    pub label: &'static str,
    pub about: &'static str,
    pub control: Control,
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
                ..
            } => Self::Number {
                value,
                least: *least,
                most: *most,
                step: *step,
                unit,
                is_whole: *is_whole,
                is_slid: *is_slid,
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
            ..
        } = self
        else {
            return None;
        };

        let wanted = least + (most - least) * share.clamp(0.0, 1.0);
        let next = ((wanted / step).round() * step).clamp(*least, *most);

        ((next - value).abs() > step / 2.0).then(|| number(next, *is_whole))
    }

    pub fn share(&self) -> f32 {
        match self {
            Self::Number {
                value, least, most, ..
            } => ((value - least) / (most - least)).clamp(0.0, 1.0) as f32,
            _ => 0.0,
        }
    }
}

impl Field {
    pub fn answers_to(&self, words: &str) -> bool {
        let options = match &self.control {
            Control::Choice(options, _) => options
                .iter()
                .map(|(name, _)| *name)
                .collect::<Vec<&str>>()
                .join(" "),
            Control::Chords(_) => self.control.shown(),
            _ => String::new(),
        };
        let all = format!(
            "{} {} {} {} {options}",
            self.label,
            self.about,
            self.key,
            self.section.name()
        )
        .to_lowercase();

        words
            .to_lowercase()
            .split_whitespace()
            .all(|word| all.contains(word))
    }

    pub fn is_struck_by(&self, chord: Chord) -> bool {
        matches!(&self.control, Control::Chords(chords) if chords.contains(&chord))
    }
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

fn grouped(value: f64) -> String {
    let whole = value as u64;

    if whole < 10_000 {
        return value.to_string();
    }

    format!("{} {:03}", whole / 1000, whole % 1000)
}

pub fn all(told: &Told<'_>) -> Vec<Field> {
    Section::ALL
        .into_iter()
        .flat_map(|section| of(section, told))
        .collect()
}

pub fn of(section: Section, told: &Told<'_>) -> Vec<Field> {
    match section {
        Section::Appearance => appearance(told),
        Section::Font => font(told),
        Section::Cursor => cursor(told.config),
        Section::Window => window(told.config),
        Section::Terminal => terminal(told.config),
        Section::Keys => keys(told.config),
    }
}

fn field(
    section: Section,
    key: &str,
    label: &'static str,
    about: &'static str,
    (control, made): (Control, Control),
) -> Field {
    Field {
        section,
        group: "",
        key: key.to_owned(),
        label,
        about,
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
        value: (f64::from(config.window.opacity.of_one()) * 100.0).round() / 100.0,
        least: 0.1,
        most: 1.0,
        step: 0.05,
        unit: "%",
        is_whole: false,
        is_slid: true,
    };
    let themes = Control::Themes((0..told.themes.len()).collect());
    let section = Section::Appearance;

    vec![
        Field {
            unless_said: "off".to_owned(),
            ..field(
                section,
                "theme",
                "Follow the desktop",
                FOLLOWS,
                (follow.clone(), follow),
            )
        },
        field(
            section,
            "window.opacity",
            "Opacity",
            "How solid the window is",
            (opacity(config), opacity(&made)),
        ),
        field(
            section,
            "window.blur",
            "Blur",
            "Soften what is behind a see-through window, where the compositor can",
            (
                Control::switch(config.window.blur),
                Control::switch(made.window.blur),
            ),
        ),
        Field {
            unless_said: vibeterm_theme::DEFAULT.to_owned(),
            ..field(
                section,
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
    let section = Section::Font;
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
        least: 6.0,
        most: 36.0,
        step: 0.5,
        unit: "pt",
        is_whole: false,
        is_slid: true,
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
            section,
            "font.size",
            "Size",
            "In points",
            (size(config), size(&made)),
        ),
        field(
            section,
            "font.letter-spacing",
            "Letter spacing",
            "Added between two letters",
            (
                spacing(config.font.letter_spacing),
                spacing(made.font.letter_spacing),
            ),
        ),
        field(
            section,
            "font.line-spacing",
            "Line spacing",
            "Added between two lines",
            (
                spacing(config.font.line_spacing),
                spacing(made.font.line_spacing),
            ),
        ),
        field(
            section,
            "font.ligatures",
            "Ligatures",
            "Join signs such as -> where the font can",
            (
                Control::switch(config.font.ligatures),
                Control::switch(made.font.ligatures),
            ),
        ),
        field(
            section,
            "font.features",
            "Features",
            "Of the font, such as zero, ss01 or -calt",
            (features(config), features(&made)),
        ),
        field(
            section,
            "font.weight",
            "Weight",
            "400 is regular, less is lighter",
            (weight(config.font.weight), weight(made.font.weight)),
        ),
        field(
            section,
            "font.bold-weight",
            "Bold weight",
            "Of what a program writes bold",
            (
                weight(config.font.bold_weight),
                weight(made.font.bold_weight),
            ),
        ),
        field(
            section,
            "font.bold",
            "Bold",
            "Another family for bold text",
            (as_the_family(&config.font.bold), as_the_family(&None)),
        ),
        field(
            section,
            "font.italic",
            "Italic",
            "Another family for italic text",
            (as_the_family(&config.font.italic), as_the_family(&None)),
        ),
        field(
            section,
            "font.bold-italic",
            "Bold italic",
            "Another family for both at once",
            (
                as_the_family(&config.font.bold_italic),
                as_the_family(&None),
            ),
        ),
        field(
            section,
            "font.fallback",
            "Fallback",
            "Families tried first for what the font lacks",
            (fallback(config), fallback(&made)),
        ),
        field(
            section,
            "font.hinting",
            "Hinting",
            "Fitted to the pixels",
            (hinting(config), hinting(&made)),
        ),
        field(
            section,
            "font.interface",
            "Interface",
            "The font of tabs and settings",
            (interface(config), interface(&made)),
        ),
        field(
            section,
            "font.family",
            "Family",
            "The font of the terminal",
            (family(config), family(&made)),
        ),
    ]
}

fn cursor(config: &Config) -> Vec<Field> {
    let made = Config::default();
    let section = Section::Cursor;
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
            section,
            "cursor.shape",
            "Shape",
            "Until a program chooses another",
            (shape(config), shape(&made)),
        ),
        field(
            section,
            "cursor.blink",
            "Blink",
            "It stops after a while without a key",
            (
                Control::switch(config.cursor.blink),
                Control::switch(made.cursor.blink),
            ),
        ),
        field(
            section,
            "cursor.motion",
            "Motion",
            "How it gets to where it goes",
            (motion(config), motion(&made)),
        ),
        field(
            section,
            "cursor.speed",
            "Speed",
            "How fast it glides or draws its trail in",
            (speed(config), speed(&made)),
        ),
    ]
}

fn window(config: &Config) -> Vec<Field> {
    let made = Config::default();
    let section = Section::Window;
    let padding = |config: &Config| counted(f64::from(config.window.padding), 0.0, 64.0, 1.0, "px");
    let gpu = |config: &Config| {
        Control::Text(
            config.window.gpu.clone().unwrap_or_default(),
            "The compositor's",
        )
    };

    vec![
        field(
            section,
            "window.columns",
            "Columns",
            "The width of a new window",
            (length(config.window.columns), length(made.window.columns)),
        ),
        field(
            section,
            "window.lines",
            "Lines",
            "The height of a new window",
            (length(config.window.lines), length(made.window.lines)),
        ),
        field(
            section,
            "window.padding",
            "Padding",
            "The room around the text",
            (padding(config), padding(&made)),
        ),
        field(
            section,
            "window.restore",
            "Restore windows",
            "Bring back windows, tabs, splits and folders at the next start",
            (
                Control::switch(config.window.restore),
                Control::switch(made.window.restore),
            ),
        ),
        field(
            section,
            "window.host-colours",
            "Colour tabs by host",
            "Each host ssh or a container leads to has its name and a colour",
            (
                Control::switch(config.window.host_colours),
                Control::switch(made.window.host_colours),
            ),
        ),
        field(
            section,
            "window.gpu",
            "GPU",
            "Part of its name; the next window uses it",
            (gpu(config), gpu(&made)),
        ),
    ]
}

fn terminal(config: &Config) -> Vec<Field> {
    let made = Config::default();
    let section = Section::Terminal;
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
    let kept = |config: &Config| {
        counted(
            config.terminal.scrollback_lines as f64,
            0.0,
            100_000.0,
            1000.0,
            "",
        )
    };
    let wheel = |config: &Config| {
        counted(
            f64::from(config.terminal.wheel_lines.a_notch()),
            1.0,
            f64::from(WheelLines::MOST),
            1.0,
            "",
        )
    };
    let after = |config: &Config| {
        counted(
            f64::from(config.terminal.notify_after),
            0.0,
            3600.0,
            5.0,
            "s",
        )
    };

    vec![
        field(
            section,
            "terminal.shell",
            "Shell",
            "What a new tab runs",
            (shell(config), shell(&made)),
        ),
        field(
            section,
            "terminal.editor",
            "Editor",
            "Opens a path pressed with Ctrl, at its line",
            (editor(config), editor(&made)),
        ),
        field(
            section,
            "terminal.scrollback-lines",
            "Scrollback",
            "Lines kept once they leave the screen",
            (kept(config), kept(&made)),
        ),
        field(
            section,
            "terminal.scrollbar",
            "Scroll bar",
            "Seen while scrolling and under the pointer, always, or never",
            (scrollbar(config), scrollbar(&made)),
        ),
        field(
            section,
            "terminal.copy-on-select",
            "Copy on select",
            "To the clipboard, not only the selection",
            switches(|config| config.terminal.copy_on_select),
        ),
        field(
            section,
            "terminal.right-click",
            "Right click",
            "A menu, the selection up to there, or copy and paste",
            (right_click(config), right_click(&made)),
        ),
        field(
            section,
            "terminal.web-search",
            "Web search",
            "Where the menu looks up a selection, put in place of {}",
            (web_search(config), web_search(&made)),
        ),
        field(
            section,
            "terminal.asks-before-closing",
            "Ask before closing",
            "Where something still runs",
            switches(|config| config.terminal.asks_before_closing),
        ),
        field(
            section,
            "terminal.paste-warning",
            "Warn before pasting",
            "What would run at once, or any several lines",
            (warning(config), warning(&made)),
        ),
        field(
            section,
            "terminal.click-moves-cursor",
            "Click moves the cursor",
            "In the line typed at a prompt",
            switches(|config| config.terminal.click_moves_cursor),
        ),
        field(
            section,
            "terminal.ctrl-deletes-words",
            "Ctrl deletes words",
            "With Backspace and Delete, a piece of a path at a time",
            switches(|config| config.terminal.ctrl_deletes_words),
        ),
        field(
            section,
            "terminal.password-prompt",
            "Password prompt",
            "Draw sudo's with a lock and a dot a letter",
            switches(|config| config.terminal.password_prompt),
        ),
        field(
            section,
            "terminal.smooth-scrolling",
            "Smooth scrolling",
            "Follow the wheel between lines",
            switches(|config| config.terminal.smooth_scrolling),
        ),
        field(
            section,
            "terminal.wheel-lines",
            "Wheel lines",
            "Moved for each notch",
            (wheel(config), wheel(&made)),
        ),
        field(
            section,
            "terminal.progress-bar",
            "Progress bar",
            "Along the top, where a program tells it",
            switches(|config| config.terminal.progress_bar),
        ),
        field(
            section,
            "terminal.command-marks",
            "Command marks",
            "Beside a prompt, how its command went",
            switches(|config| config.terminal.command_marks),
        ),
        field(
            section,
            "terminal.shell-marks",
            "Shell marks",
            "Teach bash and zsh to say where prompts are",
            switches(|config| config.terminal.shell_marks),
        ),
        field(
            section,
            "terminal.notify-after",
            "Notify after",
            "When a command took at least this long",
            (after(config), after(&made)),
        ),
    ]
}

fn keys(config: &Config) -> Vec<Field> {
    let made = Config::default();

    let mut fields: Vec<Field> = Action::ALL
        .iter()
        .map(|action| Field {
            group: group_of(*action),
            is_said: config.keys.is_said(*action),
            ..field(
                Section::Keys,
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

pub const GROUPS: [&str; 4] = ["Tabs", "Scrollback", "Clipboard", "Window and text"];

const fn group_of(action: Action) -> &'static str {
    match action {
        Action::OpenTab
        | Action::CloseTab
        | Action::NextTab
        | Action::PreviousTab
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
        | Action::TabThere => GROUPS[0],

        Action::Search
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
        | Action::ClearScrollback => GROUPS[1],

        Action::Copy
        | Action::Paste
        | Action::PasteSelection
        | Action::SelectAll
        | Action::SelectByKeys
        | Action::OpenByLetters
        | Action::CopyByLetters => GROUPS[2],

        _ => GROUPS[3],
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
    }
}
