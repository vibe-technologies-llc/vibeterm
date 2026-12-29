use vibeterm_config::Design;

use super::{
    Chrome, ChromeLook, Part, Placed, STATE, Seen, draw_closing, draw_state, lens,
    parts_from_the_right, scrolled_to_show, window_parts,
};
use crate::{Along, Ink, Measure, Rect, Sketch, State, Tab, Tabs, mixed};

const HEIGHT: f32 = 36.0;
const TALL: f32 = 26.0;
const BUTTON: f32 = 28.0;
const ASIDE: f32 = 6.0;
const GAP: f32 = 2.0;
const LEAST_TO_MOVE_BY: f32 = 60.0;
const WIDEST: f32 = 260.0;
const NARROWEST: f32 = 34.0;
const LEFT: f32 = 8.0;
const RIGHT: f32 = 10.0;
const BETWEEN: f32 = 7.0;
const PERCENT_ASIDE: f32 = 8.0;
const CLOSING: f32 = 18.0;

pub fn height(measure: &Measure) -> f32 {
    measure
        .of(HEIGHT)
        .max(measure.plain.height + measure.of(10.0))
}

pub fn laid_out(tabs: &Tabs, window: Rect, measure: &Measure, look: ChromeLook) -> Chrome {
    let height = height(measure);
    let tall = measure.of(TALL).max(measure.plain.height + measure.of(2.0));

    let top = ((height - tall) / 2.0).round();
    let button = (measure.of(BUTTON), tall);
    let gap = measure.of(GAP);
    let left = measure.of(ASIDE);

    let (mut parts, right) = parts_from_the_right(
        window_parts(look).chain([Part::Settings]),
        window.width - left,
        top,
        button,
        gap,
    );

    let room = (right - left - button.0 - gap - measure.of(LEAST_TO_MOVE_BY)).max(button.0);
    let widths = widths(tabs, room, measure);
    let whole: f32 = widths.iter().sum::<f32>() + gap * (widths.len() - 1) as f32;

    let shown = whole.min(room);

    let place = tabs.focused_place();
    let start = widths[..place].iter().sum::<f32>() + gap * place as f32;

    let scrolled = scrolled_to_show((start, start + widths[place]), shown, whole);

    let mut at = left - scrolled;

    let placed = tabs
        .open()
        .iter()
        .zip(widths)
        .map(|(tab, width)| {
            let rect = Rect::new(at.round(), top, width, tall);
            let side = measure.of(CLOSING);
            let can_close = width > measure.of(3.0 * NARROWEST);

            at += width + gap;

            Placed {
                id: tab.id,
                rect,
                closing: can_close.then(|| {
                    Rect::new(
                        rect.right() - side - measure.of(5.0),
                        rect.y + ((tall - side) / 2.0).round(),
                        side,
                        side,
                    )
                }),
            }
        })
        .collect();

    parts.push((
        Part::OpenTab,
        Rect::new(left + shown + gap, top, button.0, tall),
    ));

    Chrome {
        design: Design::Beside,
        whole: Rect { height, ..window },
        body: Rect {
            y: height,
            height: (window.height - height).max(1.0),
            ..window
        },
        gap: None,
        strip: Rect::new(left, 0.0, shown, height),
        tabs: placed,
        parts,
    }
}

fn widths(tabs: &Tabs, room: f32, measure: &Measure) -> Vec<f32> {
    let gap = measure.of(GAP);
    let least = measure.of(NARROWEST);
    let focused = tabs.focused_place();

    let wanted: Vec<f32> = tabs
        .open()
        .iter()
        .enumerate()
        .map(|(place, tab)| wanted(tab, place == focused, measure))
        .collect();

    let gaps = gap * (wanted.len() - 1) as f32;
    let others: f32 = wanted.iter().sum::<f32>() - wanted[focused];
    let left = (room - gaps - wanted[focused]).max(0.0);

    if others <= left {
        return wanted;
    }

    let share = left / others;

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

fn wanted(tab: &Tab, is_focused: bool, measure: &Measure) -> f32 {
    let percent = match tab.state() {
        State::Running(percent) => {
            measure.width_of(&format!("{percent}%")) + measure.of(PERCENT_ASIDE)
        }

        _ => 0.0,
    };
    let closing = if is_focused {
        measure.of(CLOSING + 2.0)
    } else {
        0.0
    };
    let around = measure.of(LEFT + STATE + BETWEEN + RIGHT);

    (around + measure.width_of(&tab.title) + percent + closing)
        .min(measure.of(WIDEST) + closing)
        .ceil()
}

pub fn draw(chrome: &Chrome, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let radius = on.of(7.0);

    on.fill(chrome.whole, wear.bar, 0.0);
    on.clip_to(Some(chrome.strip));

    if let Some((_, placed)) = chrome
        .placed(seen.tabs)
        .find(|(tab, _)| seen.is_focused(tab))
    {
        lens(placed.rect, radius, Along::Across, wear.lifted, on);
    }

    for (tab, placed) in chrome.placed(seen.tabs) {
        draw_tab(tab, placed, seen, on);
    }

    on.clip_to(None);
    chrome.draw_buttons(radius, wear.bar, seen, on);
}

fn draw_tab(tab: &Tab, placed: &Placed, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let rect = placed.rect;
    let state = tab.state();
    let is_focused = seen.is_focused(tab);
    let is_pointed = seen.is_pointed(tab);

    let behind = match state {
        _ if is_focused => wear.lifted,
        State::Waiting => mixed(wear.bar, wear.warning, 0.17),
        _ if is_pointed => wear.raised,
        _ => wear.bar,
    };
    let is_bright = is_focused && seen.look.is_active || is_pointed || tab.mark.is_some();
    let colour = if is_bright || state == State::Waiting {
        wear.text
    } else {
        wear.faint
    };

    if !is_focused && behind != wear.bar {
        on.fill(rect, behind, on.of(7.0));
    }

    let glyph = Rect::new(rect.x + on.of(LEFT), rect.y, on.of(STATE), rect.height);
    let left = glyph.right() + on.of(BETWEEN);

    draw_state(state, glyph, behind, on);

    let mut right = rect.right() - on.of(RIGHT);

    if let Some(closing) = placed.closing.filter(|_| is_focused || is_pointed) {
        draw_closing(tab, closing, behind, seen, on);
        right = closing.x - on.of(3.0);
    }

    if let State::Running(percent) = state {
        let told = format!("{percent}%");
        let width = on.measure.width_of(&told);

        if right - left > width * 2.0 {
            on.right(
                Rect::new(right - width, rect.y, width, rect.height),
                &told,
                Ink::of(wear.accent_ink, behind),
            );
            right -= width + on.of(PERCENT_ASIDE);
        }
    }

    let room = (right - left).max(0.0);
    let title = on.measure.fitted_at_both_ends(&tab.title, room, false);

    on.left(
        Rect::new(left, rect.y, room, rect.height),
        &title,
        Ink::of(colour, behind),
    );
}
