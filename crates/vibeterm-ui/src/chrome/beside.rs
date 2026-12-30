use vibeterm_config::TabStyle;

use super::{
    Chrome, ChromeLook, ICON, Part, Placed, STATE, Seen, SettingsPlaced, draw_closing, draw_host,
    draw_state, parts_from_the_right, scrolled_to_show, width_of_a_host, window_parts,
};
use crate::{
    Coming, Entrance, Glider, Host, Icon, Ink, Measure, Moving, Name, Rect, Sketch, State, Tab,
    Tabs, Tint, mixed, wear::TINTED,
};

const HEIGHT: f32 = 38.0;
const TALL: f32 = 32.0;
const BUTTON_TALL: f32 = 26.0;
const BUTTON: f32 = 28.0;
const ASIDE: f32 = 9.0;
const FOOT: f32 = 9.0;
const GAP: f32 = 2.0;
const INSET: f32 = 2.0;
const PARTING: f32 = 18.0;
const LEAST_TO_MOVE_BY: f32 = 60.0;
const WIDEST: f32 = 260.0;
const NARROWEST: f32 = 34.0;
const NARROWEST_WITH_ROOM: f32 = 110.0;
const LEFT: f32 = 10.0;
const RIGHT: f32 = 10.0;
const BETWEEN: f32 = 7.0;
const PERCENT_ASIDE: f32 = 8.0;
const CLOSING: f32 = 18.0;
const BEFORE_A_FOLDER: f32 = 6.0;
const LEAST_NAME: f32 = 70.0;
const LEAST_BESIDE_A_HOST: f32 = 24.0;
const MAP_WIDE: f32 = 20.0;
const MAP_TALL: f32 = 14.0;
const SETTINGS: &str = "Settings";

pub fn height(measure: &Measure) -> f32 {
    measure
        .of(HEIGHT)
        .max(measure.plain.height + measure.of(10.0))
}

pub fn laid_out(tabs: &Tabs, window: Rect, measure: &Measure, look: ChromeLook) -> Chrome {
    let height = height(measure);
    let tall = measure.of(TALL).max(measure.plain.height + measure.of(4.0));

    let top = height - tall;

    let button = (
        measure.of(BUTTON),
        measure
            .of(BUTTON_TALL)
            .max(measure.plain.height + measure.of(2.0)),
    );
    let button_top = ((height - button.1) / 2.0).round();
    let gap = measure.of(GAP);
    let left = measure.of(ASIDE);

    let (mut parts, right) = parts_from_the_right(
        window_parts(look).chain([Part::Settings]),
        window.width - measure.of(6.0),
        button_top,
        button,
        gap,
    );

    let room = (right - left - button.0 - gap - measure.of(LEAST_TO_MOVE_BY)).max(button.0);
    let widths = widths(tabs, room, measure, look);
    let whole: f32 = widths.iter().sum::<f32>() + gap * (widths.len() - 1) as f32;

    let shown = whole.min(room);

    let place = place_of_what_is_open(tabs, look);
    let start = widths[..place].iter().sum::<f32>() + gap * place as f32;

    let scrolled = scrolled_to_show((start, start + widths[place]), shown, whole);

    let mut at = left - scrolled;

    let mut places = widths.into_iter().enumerate().map(|(number, width)| {
        let rect = Rect::new(at.round(), top, width, tall);
        let can_close = number == place || width > measure.of(3.0 * NARROWEST);

        at += width + gap;
        (rect, can_close.then(|| closing_in(rect, measure)))
    });

    let placed = tabs
        .open()
        .iter()
        .zip(places.by_ref())
        .map(|(tab, (rect, closing))| Placed {
            id: tab.id,
            rect,
            closing,
        })
        .collect();
    let settings = places
        .next()
        .map(|(rect, closing)| SettingsPlaced { rect, closing });

    parts.push((
        Part::OpenTab,
        Rect::new(
            left + shown + measure.of(FOOT) / 2.0,
            top + ((tall - button.1) / 2.0).round(),
            button.0,
            button.1,
        ),
    ));

    Chrome {
        whole: Rect { height, ..window },
        body: Rect {
            y: height,
            height: (window.height - height).max(1.0),
            ..window
        },
        settings,
        held: None,
        strip: Rect::new(left, 0.0, shown, height),
        tabs: placed,
        parts,
    }
}

fn closing_in(tab: Rect, measure: &Measure) -> Rect {
    let square = measure.beside_the_letters(tab, CLOSING);

    Rect {
        x: tab.right() - square.width - measure.of(5.0),
        ..square
    }
}

fn place_of_what_is_open(tabs: &Tabs, look: ChromeLook) -> usize {
    if look.has_the_settings && look.is_in_the_settings {
        tabs.open().len()
    } else {
        tabs.focused_place()
    }
}

fn wanted_by_the_settings(is_open: bool, measure: &Measure) -> f32 {
    let around = measure.of(LEFT + STATE + BETWEEN + RIGHT);

    (around + measure.width_of(SETTINGS) + room_to_close(is_open, measure))
        .max(measure.of(NARROWEST_WITH_ROOM))
        .ceil()
}

fn room_to_close(is_open: bool, measure: &Measure) -> f32 {
    if is_open {
        measure.of(CLOSING + 2.0)
    } else {
        0.0
    }
}

fn widths(tabs: &Tabs, room: f32, measure: &Measure, look: ChromeLook) -> Vec<f32> {
    let gap = measure.of(GAP);
    let least = measure.of(NARROWEST);
    let focused = place_of_what_is_open(tabs, look);
    let settings = look
        .has_the_settings
        .then(|| wanted_by_the_settings(look.is_in_the_settings, measure));

    let wanted: Vec<f32> = tabs
        .open()
        .iter()
        .enumerate()
        .map(|(place, tab)| wanted(tab, place == focused, measure, look))
        .chain(settings)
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

fn host_told(tab: &Tab, look: ChromeLook) -> Option<&Host> {
    tab.host().filter(|_| look.tells_hosts)
}

fn wanted(tab: &Tab, is_focused: bool, measure: &Measure, look: ChromeLook) -> f32 {
    let percent = match tab.state() {
        State::Running(percent) => {
            measure.width_of(&format!("{percent}%")) + measure.of(PERCENT_ASIDE)
        }

        _ => 0.0,
    };
    let closing = room_to_close(is_focused, measure);
    let together = if tab.is_typing_in_all() {
        measure.of(14.0 + 5.0)
    } else {
        0.0
    };
    let host = host_told(tab, look);
    let chip = host.map_or(0.0, |host| {
        width_of_a_host(host, measure) + measure.of(BETWEEN)
    });
    let name = host.map_or_else(|| tab.name().clone(), |host| tab.name_beside(host));

    let around = measure.of(LEFT + width_of_a_sign(tab) + BETWEEN + RIGHT) + together + chip;
    let folder = name.folder.as_ref().map_or(0.0, |folder| {
        measure.width_of(folder) + measure.of(BEFORE_A_FOLDER)
    });

    (around + measure.width_of(&name.what) + folder + percent + closing)
        .clamp(
            measure.of(NARROWEST_WITH_ROOM),
            measure.of(WIDEST) + closing + chip,
        )
        .ceil()
}

pub fn draw(chrome: &Chrome, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let ground = seen.ground(&wear);
    let foot = on.of(FOOT);

    on.fill(chrome.whole, wear.bar, 0.0);

    on.clip_to(Some(Rect {
        x: chrome.strip.x - foot,
        width: chrome.strip.width + 2.0 * foot,
        ..chrome.strip
    }));

    let are_parted = seen.look.style == TabStyle::Lines && chrome.held.is_none();

    let foot = match seen.look.style {
        TabStyle::Filled => on.of((GAP + INSET) / 2.0),
        TabStyle::Lines => foot,
    };

    if let Some(settings) = chrome.settings {
        draw_the_ground_of_the_settings(settings.rect, seen, on);
    }

    chrome.draw_tabs(
        seen,
        on,
        |tab, placed, on| draw_the_ground(tab, placed.rect, seen, on),
        |placed, rect, is_held, on| {
            let stays = seen.look.style == TabStyle::Filled;
            let who = placed.map_or(Entrance::MarkOfTheSettings, |placed| {
                Entrance::MarkOfATab(placed.id)
            });

            if stays {
                on.come(Coming {
                    is_held,
                    ..Coming::from(who, (0.0, 0.0)).at((rect.x, rect.y))
                });
            }

            on.moving(Moving::Joined {
                who: Glider::Lens,
                rect,
                tint: Tint::solid(ground),
                behind: wear.bar,
                radius: on.of(FOOT),
                foot,
                is_held: is_held || stays,
            });

            if stays {
                on.entered();
            }
        },
        |place, tab, placed, on| {
            let is_parted = are_parted
                && place > 0
                && !seen.is_focused(tab)
                && !seen.is_focused(&seen.tabs.open()[place - 1]);

            if is_parted {
                draw_what_parts(placed.rect, on);
            }

            draw_tab(tab, placed, seen, on);
        },
    );

    if let Some(settings) = chrome.settings {
        let is_parted = are_parted
            && !seen.look.is_in_the_settings
            && !seen
                .tabs
                .open()
                .last()
                .is_some_and(|tab| seen.is_focused(tab));

        draw_the_settings(settings, is_parted, seen, on);
    }

    on.clip_to(None);
    chrome.draw_buttons(on.of(7.0), wear.bar, seen, on);
}

fn ground_within(tab: Rect, on: &Sketch<'_>) -> Rect {
    let within = tab.inset(on.of(INSET));

    Rect {
        height: within.height - on.of(1.0),
        ..within
    }
}

fn draw_the_ground(tab: &Tab, rect: Rect, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let is_focused = seen.is_focused(tab);
    let is_pointed = seen.is_pointed(tab);
    let host = host_told(tab, seen.look);

    let within = ground_within(rect, on);
    let colour = seen.ground_at_rest(is_pointed, on.wear);
    let colour = host.map_or(colour, |host| {
        mixed(colour, on.wear.colour_of_a_host(host.colour), TINTED)
    });

    on.glow(
        Part::Tab(tab.id),
        within,
        colour,
        on.of(7.0),
        !is_focused && (seen.has_a_ground(is_pointed) || host.is_some()),
    );
}

fn draw_the_ground_of_the_settings(rect: Rect, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let is_pointed = seen.is_at_the_settings();
    let within = ground_within(rect, on);

    on.come(
        Coming::from(Entrance::GroundOfTheSettings, (0.0, 0.0))
            .at((rect.x, rect.y))
            .unfolding(rect.width),
    );
    on.glow(
        Part::SettingsTab,
        within,
        seen.ground_at_rest(is_pointed, on.wear),
        on.of(7.0),
        !seen.look.is_in_the_settings && seen.has_a_ground(is_pointed),
    );
    on.entered();
}

fn draw_the_settings(
    placed: SettingsPlaced,
    is_parted: bool,
    seen: &Seen<'_>,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let tab = placed.rect;
    let icon = Rect {
        x: tab.x + on.of(LEFT),
        width: on.of(STATE),
        ..tab
    };
    let left = icon.right() + on.of(BETWEEN);

    let is_focused = seen.look.is_in_the_settings;
    let is_pointed = seen.is_at_the_settings();

    let (behind, colour) = match (is_focused, is_pointed) {
        (true, _) => (seen.ground(&wear), wear.text),
        (_, true) => (seen.ground_at_rest(true, &wear), wear.text),
        _ => (seen.ground_at_rest(false, &wear), wear.faint),
    };
    let sign = if is_focused { wear.accent_ink } else { colour };

    on.come(
        Coming::from(Entrance::SettingsTab, (0.0, 0.0))
            .at((tab.x, tab.y))
            .unfolding(tab.width),
    );

    if is_parted {
        draw_what_parts(tab, on);
    }

    on.icon(
        on.measure.beside_the_letters(icon, ICON),
        Icon::Settings,
        sign,
        behind,
    );

    let mut right = tab.right() - on.of(RIGHT);

    if let Some(closing) = placed.closing.filter(|_| is_focused || is_pointed) {
        draw_closing(Part::LeaveSettings, closing, behind, seen, on);
        right = closing.x - on.of(3.0);
    }

    on.left(
        Rect {
            x: left,
            width: (right - left).max(0.0),
            ..tab
        },
        SETTINGS,
        Ink::of(colour, behind),
    );
    on.entered();
}

fn draw_what_parts(tab: Rect, on: &mut Sketch<'_>) {
    let thin = on.thin();
    let line = tab.centered(thin, on.of(PARTING));

    on.fill(Rect { x: tab.x, ..line }, on.wear.off, 0.0);
}

fn draw_tab(tab: &Tab, placed: &Placed, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let rect = placed.rect;
    let state = tab.state();
    let is_focused = seen.is_focused(tab);
    let is_pointed = seen.is_pointed(tab);

    let host = host_told(tab, seen.look);
    let behind = if is_focused {
        seen.ground(&wear)
    } else {
        seen.ground_at_rest(is_pointed, &wear)
    };
    let behind = host.map_or(behind, |host| {
        mixed(behind, wear.colour_of_a_host(host.colour), TINTED)
    });
    let is_bright = is_focused && seen.look.is_active || is_pointed || tab.is_marked();

    let colour = match state {
        State::Waiting if !is_focused => wear.warning,
        _ if is_bright || host.is_some() => wear.text,
        _ => wear.faint,
    };

    let marked = ground_within(rect, on);

    on.glow(
        (Part::Tab(tab.id), "on a host"),
        marked,
        behind,
        on.of(7.0),
        is_focused && host.is_some(),
    );

    let glyph = Rect::new(
        rect.x + on.of(LEFT),
        rect.y,
        on.of(width_of_a_sign(tab)),
        rect.height,
    );
    let mut left = glyph.right() + on.of(BETWEEN);

    if tab.is_split() {
        draw_map(tab, glyph, on);
    } else {
        draw_state(state, glyph, behind, on);
    }

    if tab.is_typing_in_all() {
        let sign = Rect::new(left, rect.y, on.of(14.0), rect.height);

        on.icon(
            on.measure.beside_the_letters(sign, ICON),
            Icon::Together,
            wear.together,
            behind,
        );
        left = sign.right() + on.of(5.0);
    }

    let mut right = rect.right() - on.of(RIGHT);

    if let Some(closing) = placed.closing.filter(|_| is_focused || is_pointed) {
        draw_closing(Part::CloseTab(tab.id), closing, behind, seen, on);
        right = closing.x - on.of(3.0);
    }

    if let State::Running(percent) = state {
        let told = format!("{percent}%");
        let width = on.measure.width_of(&told);

        if right - left > width * 2.0 {
            on.right(
                Rect::new(right - width, rect.y, width, rect.height),
                &told,
                Ink::of(wear.faint, behind),
            );
            right -= width + on.of(PERCENT_ASIDE);
        }
    }

    let has_room = |host: &&Host| {
        right - left >= width_of_a_host(host, on.measure) + on.of(BETWEEN + LEAST_BESIDE_A_HOST)
    };

    if let Some(host) = host.filter(has_room) {
        left += draw_host(host, Rect { x: left, ..rect }, on) + on.of(BETWEEN);
    }

    let within = Rect::new(left, rect.y, (right - left).max(0.0), rect.height);
    let name = host.map_or_else(|| tab.name().clone(), |host| tab.name_beside(host));

    draw_name(&name, within, Ink::of(colour, behind), on);
}

pub fn draw_name(name: &Name, within: Rect, ink: Ink, on: &mut Sketch<'_>) {
    let what = on.measure.width_of(&name.what);
    let before = on.of(BEFORE_A_FOLDER);

    let folder = name.folder.as_deref().filter(|folder| {
        let left = within.width - before - on.measure.width_of(folder);

        left >= what.min(on.of(LEAST_NAME))
    });
    let room = folder.map_or(within.width, |folder| {
        within.width - before - on.measure.width_of(folder)
    });
    let title = on.measure.fitted_at_both_ends(&name.what, room, false);

    let taken = on.left(
        Rect {
            width: room,
            ..within
        },
        &title,
        ink,
    );

    if let Some(folder) = folder {
        let left = within.x + taken + before;

        on.left(
            Rect {
                x: left,
                width: within.right() - left,
                ..within
            },
            folder,
            Ink::of(on.wear.faint, ink.behind),
        );
    }
}

fn draw_map(tab: &Tab, within: Rect, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let map = within.centered(within.width, on.of(MAP_TALL));
    let gap = on.of(1.5).max(1.0);

    for (pane, rect) in tab.split().laid_out(map, gap).panes {
        if let Some(pane) = tab.pane(pane) {
            on.fill(rect, super::colour_of(pane.state(), &wear), on.of(2.0));
        }
    }
}

fn width_of_a_sign(tab: &Tab) -> f32 {
    if tab.is_split() { MAP_WIDE } else { STATE }
}
