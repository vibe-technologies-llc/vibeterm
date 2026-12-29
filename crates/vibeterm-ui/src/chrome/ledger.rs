use vibeterm_config::Design;

use super::{
    Chrome, ChromeLook, Cover, Part, Placed, Seen, lens, parts_from_the_right, scrolled_to_show,
    window_parts,
};
use crate::{Along, Ink, Measure, Moving, Rect, Size, Sketch, State, Tab, Tabs, Tint};

const HEIGHT: f32 = 24.0;
const BUTTON: f32 = 27.0;
const ASIDE: f32 = 9.0;
const BETWEEN: f32 = 7.0;
const LEAST_TO_MOVE_BY: f32 = 60.0;
const WIDEST: f32 = 300.0;
const NARROWEST: f32 = 40.0;
const SETTINGS: &str = "settings";

pub fn height(measure: &Measure) -> f32 {
    measure
        .of(HEIGHT)
        .max(measure.plain.height + measure.of(4.0))
}

pub fn laid_out(tabs: &Tabs, window: Rect, measure: &Measure, look: ChromeLook) -> Chrome {
    let height = height(measure);
    let whole = Rect {
        y: window.height - height,
        height,
        ..window
    };
    let body = Rect {
        height: (window.height - height).max(1.0),
        ..window
    };

    let mut chrome = Chrome {
        design: Design::Ledger,
        whole,
        body,
        gap: None,
        held: None,
        strip: Rect::default(),
        tabs: Vec::new(),
        parts: Vec::new(),
    };

    let is_in_settings = look.cover == Some(Cover::Settings);

    if look.cover.is_some() && !is_in_settings {
        chrome.gap = Some(whole);
        return chrome;
    }

    let button = measure.of(BUTTON);
    let (parts, right) = parts_from_the_right(
        window_parts(look).chain((!is_in_settings).then_some(Part::Settings)),
        window.width,
        whole.y,
        (button, height),
        0.0,
    );
    let beside = if is_in_settings {
        measure.width_of(SETTINGS) + 2.0 * measure.of(ASIDE)
    } else {
        button
    };

    let room = (right - beside - measure.of(LEAST_TO_MOVE_BY)).max(button);
    let widths = widths(tabs, room, measure);
    let all: f32 = widths.iter().sum();

    let shown = all.min(room);
    let place = tabs.focused_place();
    let start: f32 = widths[..place].iter().sum();

    let scrolled = scrolled_to_show((start, start + widths[place]), shown, all);

    let mut at = -scrolled;

    chrome.parts = parts;
    chrome.parts.push((
        if is_in_settings {
            Part::Settings
        } else {
            Part::OpenTab
        },
        Rect::new(shown, whole.y, beside, height),
    ));
    chrome.strip = Rect {
        width: shown,
        ..whole
    };
    chrome.tabs = tabs
        .open()
        .iter()
        .zip(widths)
        .map(|(tab, width)| {
            let rect = Rect::new(at, whole.y, width, height);

            at += width;

            Placed {
                id: tab.id,
                rect,
                closing: None,
            }
        })
        .collect();

    chrome
}

fn widths(tabs: &Tabs, room: f32, measure: &Measure) -> Vec<f32> {
    let least = measure.of(NARROWEST);
    let wanted: Vec<f32> = tabs
        .open()
        .iter()
        .enumerate()
        .map(|(place, tab)| wanted(place, tab, measure))
        .collect();
    let focused = tabs.focused_place();

    let others = wanted.iter().sum::<f32>() - wanted[focused];
    let left = (room - wanted[focused]).max(0.0);

    let share = (left / others.max(1.0)).min(1.0);

    wanted
        .into_iter()
        .enumerate()
        .map(|(place, width)| {
            if place == focused {
                width.min(room)
            } else {
                (width * share).floor().max(least)
            }
        })
        .collect()
}

fn wanted(place: usize, tab: &Tab, measure: &Measure) -> f32 {
    let number = measure.width_of(&(place + 1).to_string());
    let sign = sign_of(tab.state()).map_or(0.0, |sign| {
        measure.of(BETWEEN) + measure.width_as(Size::Plain, true, &sign.text())
    });
    let around = 2.0 * measure.of(ASIDE) + measure.of(BETWEEN);

    (around + number + measure.width_of(&tab.name().whole) + sign)
        .min(measure.of(WIDEST))
        .ceil()
}

enum Sign {
    Turning,
    Said(String),
}

impl Sign {
    fn text(&self) -> String {
        match self {
            Self::Turning => "⠋".to_owned(),
            Self::Said(text) => text.clone(),
        }
    }
}

fn sign_of(state: State) -> Option<Sign> {
    Some(match state {
        State::Idle => return None,
        State::Working => Sign::Turning,
        State::Running(percent) => Sign::Said(format!("{percent}%")),
        State::Waiting => Sign::Said("?".to_owned()),
        State::Done => Sign::Said("✓".to_owned()),
        State::Failed => Sign::Said("✗".to_owned()),
        State::Called => Sign::Said("●".to_owned()),
    })
}

pub fn draw(chrome: &Chrome, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let is_in_settings = seen.look.cover == Some(Cover::Settings);

    on.fill(chrome.whole, wear.raised, 0.0);

    if !chrome.tabs.is_empty() {
        on.clip_to(Some(chrome.strip));

        chrome.draw_tabs(
            seen,
            on,
            |placed, on| {
                if !is_in_settings {
                    let is_held = chrome.is_held(placed);

                    lens(placed.rect, 0.0, Along::Across, wear.accent, is_held, on);
                }
            },
            |place, tab, placed, on| draw_tab(place, tab, placed.rect, is_in_settings, seen, on),
        );
        on.clip_to(None);
    }

    for (part, rect) in &chrome.parts {
        if is_in_settings && *part == Part::Settings {
            on.fill(*rect, wear.accent, 0.0);
            on.middle(*rect, SETTINGS, Ink::of(wear.on_accent, wear.accent));
        } else {
            super::draw_button(*part, *rect, 0.0, wear.raised, seen, on);
        }
    }
}

fn draw_tab(
    place: usize,
    tab: &Tab,
    rect: Rect,
    is_in_settings: bool,
    seen: &Seen<'_>,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let state = tab.state();
    let is_focused = seen.is_focused(tab) && !is_in_settings;

    let (behind, colour) = if is_focused {
        (wear.accent, wear.on_accent)
    } else if state == State::Waiting {
        (wear.warning, wear.ground)
    } else if seen.is_pointed(tab) {
        (wear.lifted, wear.text)
    } else if tab.is_marked() {
        (wear.raised, wear.text)
    } else {
        (wear.raised, wear.faint)
    };
    let sign_colour = match state {
        _ if is_focused || state == State::Waiting => colour,
        State::Done => wear.success,
        State::Failed => wear.danger,
        _ => wear.accent_ink,
    };

    on.glow(
        Part::Tab(tab.id),
        rect,
        behind,
        0.0,
        !is_focused && behind != wear.raised,
    );

    let aside = on.of(ASIDE);
    let between = on.of(BETWEEN);
    let ink = Ink::of(colour, behind);
    let number = (place + 1).to_string();
    let inner = Rect {
        x: rect.x + aside,
        width: (rect.width - 2.0 * aside).max(0.0),
        ..rect
    };

    let left = inner.x + on.left(inner, &number, ink) + between;
    let mut right = inner.right();

    if let Some(sign) = sign_of(state) {
        let text = sign.text();
        let width = on.measure.width_as(Size::Plain, true, &text);
        let at = Rect {
            x: right - width,
            width,
            ..rect
        };

        if at.x > left {
            match sign {
                Sign::Turning => {
                    let y = on.measure.plain.top_within(rect.y, rect.height);

                    on.moving(Moving::Spinner {
                        x: at.x.round(),
                        y,
                        tint: Tint::solid(sign_colour),
                        behind,
                    });
                }

                Sign::Said(text) => {
                    on.left(
                        at,
                        &text,
                        Ink::of(sign_colour, behind).bold_if(state == State::Waiting),
                    );
                }
            }

            right = at.x - between;
        }
    }

    let room = (right - left).max(0.0);
    let title = on
        .measure
        .fitted_at_both_ends(&tab.name().whole, room, false);

    on.left(
        Rect {
            x: left,
            width: room,
            ..rect
        },
        &title,
        ink,
    );
}
