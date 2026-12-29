use vibeterm_config::Design;

use super::{
    Chrome, ChromeLook, Part, Placed, STATE, Seen, colour_of, draw_state, parts_from_the_right,
    sweep, window_parts,
};
use crate::{
    Along, Coming, Entrance, Glider, Ink, Measure, Rect, Size, Sketch, State, Tab, Tabs, mixed,
    sketch::named,
};

pub const HEIGHT: f32 = 10.0;

const REACHED_WITHIN: f32 = 12.0;
const OPEN: f32 = 40.0;
const ASIDE: f32 = 10.0;
const GAP: f32 = 4.0;
const THIN: f32 = 3.0;
const THICK: f32 = 6.0;
const TALL: f32 = 28.0;
const TAG: f32 = 22.0;
const LEAST_TO_MOVE_BY: f32 = 60.0;

pub fn laid_out(tabs: &Tabs, window: Rect, measure: &Measure, look: ChromeLook) -> Chrome {
    let height = measure.of(HEIGHT);
    let aside = measure.of(ASIDE);
    let gap = measure.of(GAP);
    let tall = measure.of(TALL);
    let open = measure.of(OPEN);

    let top = ((open - tall) / 2.0).round();

    let mut parts = Vec::new();
    let mut right = window.width - aside;

    if look.is_reached {
        let asked = window_parts(look).chain([Part::Settings, Part::OpenTab]);
        let (placed, left) = parts_from_the_right(
            asked,
            window.width - measure.of(8.0),
            top,
            (tall, tall),
            measure.of(2.0),
        );

        parts = placed;
        right = left - measure.of(LEAST_TO_MOVE_BY);
    }

    let count = tabs.open().len() as f32;
    let room = (right - aside).max(count);

    let each = ((room - gap * (count - 1.0)) / count).max(1.0);
    let gap = if each > 1.0 { gap } else { 0.0 };

    let placed: Vec<Placed> = (0..)
        .zip(tabs.open())
        .map(|(place, tab)| {
            let left = (aside + (each + gap) * place as f32).round();
            let end = (aside + (each + gap) * place as f32 + each).round();

            let (y, height) = if look.is_reached {
                (top, tall)
            } else {
                (0.0, height)
            };

            Placed {
                id: tab.id,
                rect: Rect::new(left, y, end - left, height),
                closing: None,
            }
        })
        .collect();

    if !look.is_reached {
        parts.extend(tags(tabs, &placed, window, measure));
    }

    Chrome {
        design: Design::Hairline,
        whole: Rect {
            height: if look.is_reached {
                open
            } else {
                measure.of(REACHED_WITHIN)
            },
            ..window
        },
        body: Rect {
            y: height,
            height: (window.height - height).max(1.0),
            ..window
        },
        gap: None,
        held: None,
        strip: Rect::new(aside, 0.0, room + 1.0, open),
        tabs: placed,
        parts,
    }
}

fn told_of(tab: &Tab) -> String {
    let mut says = tab.says().chars();

    let first = says.next().map(|first| first.to_lowercase().to_string());

    format!(
        "{} {}{}",
        tab.name().whole,
        first.unwrap_or_default(),
        says.as_str()
    )
}

fn tags(tabs: &Tabs, placed: &[Placed], window: Rect, measure: &Measure) -> Vec<(Part, Rect)> {
    let aside = measure.of(ASIDE);
    let mut taken_to = 0.0;
    let mut tags = Vec::new();

    for (tab, placed) in tabs.open().iter().zip(placed) {
        let is_told = tab.has_just_called() && tab.state() == State::Waiting;

        if tab.id == tabs.focused().id || !is_told {
            continue;
        }

        let width = (measure.width_in(Size::Small, &told_of(tab)) + 2.0 * aside)
            .min(window.width / 2.0)
            .ceil();
        let middle = placed.rect.x + placed.rect.width / 2.0;

        let left = (middle - width / 2.0)
            .min(window.width - aside - width)
            .max(aside)
            .round();

        if left >= taken_to {
            taken_to = left + width + aside;
            tags.push((
                Part::Tab(tab.id),
                Rect::new(left, measure.of(HEIGHT), width, measure.of(TAG)),
            ));
        }
    }

    tags
}

pub fn draw(chrome: &Chrome, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let is_reached = seen.look.is_reached;

    if is_reached {
        let whole = chrome.whole;

        on.enter(Entrance::Bar, (0.0, -14.0));
        on.shade(whole, on.of(16.0), 0.35);
        on.fill(whole, wear.bar, 0.0);
        on.fill(
            Rect::new(whole.x, whole.bottom() - on.thin(), whole.width, on.thin()),
            wear.line,
            0.0,
        );
    }

    for (tab, placed) in chrome.held_last(seen.tabs) {
        if is_reached {
            chrome.carry(placed, on);
            draw_opened(tab, placed.rect, seen, on);
        } else {
            on.come(Coming {
                fades: false,
                ..Coming::from(Entrance::Watched(tab.id), (0.0, 0.0)).at((placed.rect.x, 0.0))
            });
            draw_stroke(tab, placed.rect, seen.is_focused(tab), on);
        }

        on.entered();
    }

    if is_reached {
        chrome.draw_buttons(on.of(7.0), wear.bar, seen, on);
        on.entered();
        return;
    }

    for (part, rect) in &chrome.parts {
        let Part::Tab(id) = part else {
            continue;
        };

        if let Some(tab) = seen.tabs.open().iter().find(|tab| tab.id == *id) {
            on.enter(Entrance::Tag(*id), (0.0, -12.0));
            draw_tag(*rect, &told_of(tab), wear.warning, wear.ground, on);
            on.entered();
        }
    }
}

pub fn draw_tag(
    rect: Rect,
    text: &str,
    behind: vibeterm_core::Rgb,
    colour: vibeterm_core::Rgb,
    on: &mut Sketch<'_>,
) {
    let radius = on.of(7.0);
    let aside = on.of(ASIDE);

    on.clip_to(Some(rect));
    on.fill(
        Rect {
            y: rect.y - radius,
            height: rect.height + radius,
            ..rect
        },
        behind,
        radius,
    );
    on.clip_to(None);
    on.middle(
        Rect {
            x: rect.x + aside,
            width: rect.width - 2.0 * aside,
            ..rect
        },
        text,
        Ink::of(colour, behind).small(),
    );
}

fn draw_stroke(tab: &Tab, rect: Rect, is_focused: bool, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let tall = on.of(if is_focused { THICK } else { THIN }).max(1.0);
    let radius = tall / 2.0;
    let stroke = Rect {
        y: rect.y + ((rect.height - tall) / 2.0).round(),
        height: tall,
        ..rect
    };

    let state = tab.state();
    let colour = colour_of(state, &wear);
    let faint = mixed(wear.ground, colour, 0.35);
    let grows = Glider::Of(named(("stroke", tab.id)));
    let share = Glider::Of(named(("share", tab.id)));

    match state {
        State::Idle => on.gliding(
            grows,
            Along::Down,
            stroke,
            if is_focused { wear.text } else { colour },
            radius,
        ),

        State::Working => {
            on.fill(stroke, faint, radius);
            sweep(stroke, colour, radius, on);
        }

        State::Running(percent) => {
            on.fill(stroke, faint, radius);
            on.gliding(
                share,
                Along::Across,
                Rect {
                    width: (stroke.width * f32::from(percent.min(100)) / 100.0).round(),
                    ..stroke
                },
                colour,
                radius,
            );
        }

        _ => on.gliding(grows, Along::Down, stroke, colour, radius),
    }
}

fn draw_opened(tab: &Tab, rect: Rect, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let state = tab.state();
    let is_focused = seen.is_focused(tab);

    let behind = if is_focused || seen.is_pointed(tab) {
        wear.lifted
    } else {
        wear.raised
    };
    let glyph = Rect::new(rect.x + on.of(8.0), rect.y, on.of(STATE), rect.height);
    let left = glyph.right() + on.of(8.0);
    let room = rect.right() - on.of(8.0) - left;
    let radius = on.of(7.0).min(rect.width / 2.0);

    on.fill(rect, wear.raised, radius);
    on.glow(
        Part::Tab(tab.id),
        rect,
        wear.lifted,
        radius,
        behind == wear.lifted,
    );

    if glyph.right() > rect.right() {
        return;
    }

    draw_state(state, glyph, behind, on);

    if room > 0.0 {
        let title = on
            .measure
            .fitted_at_both_ends(&tab.name().whole, room, is_focused);

        on.left(
            Rect::new(left, rect.y, room, rect.height),
            &title,
            Ink::of(wear.text, behind).bold_if(is_focused),
        );
    }

    if let State::Running(percent) = state {
        let thin = on.of(2.0).max(1.0);

        on.fill(
            Rect::new(
                rect.x + radius,
                rect.bottom() - thin,
                ((rect.width - 2.0 * radius) * f32::from(percent.min(100)) / 100.0).round(),
                thin,
            ),
            wear.accent_ink,
            0.0,
        );
    }
}
