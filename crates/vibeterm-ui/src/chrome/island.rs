use vibeterm_config::Design;

use super::{
    Chrome, ChromeLook, Cover, Part, Placed, STATE, Seen, draw_state, parts_from_the_right,
    scrolled_to_show, window_parts,
};
use crate::{
    Along, Entrance, Glider, Icon, Ink, Lifted, Measure, Moving, Rect, Size, Sketch, State, Tab,
    TabId, Tabs, Tint, mixed, sketch::named,
};

pub const HEIGHT: f32 = 40.0;

const TOP: f32 = 5.0;
const TALL: f32 = 30.0;
const INNER: f32 = 3.0;
const PIP: f32 = 24.0;
const NEW: f32 = 26.0;
const GAP: f32 = 2.0;
const BUTTON: f32 = 28.0;
const BETWEEN: f32 = 7.0;
const LEAST_TO_MOVE_BY: f32 = 16.0;
const WIDEST_TITLE: f32 = 220.0;
const WIDEST_SAYING: f32 = 180.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fullness {
    Whole,
    WithoutSayings,
    OnlyTheFocused,
}

pub fn island_of(width: f32, height: f32, window: Rect, measure: &Measure) -> Rect {
    let width = width.min(window.width - measure.of(24.0)).round();

    Rect::new(
        ((window.width - width) / 2.0).round(),
        measure.of(TOP),
        width,
        height.round(),
    )
}

pub fn draw_island(rect: Rect, on: &mut Sketch<'_>) {
    let small = on.of(TALL + 8.0);
    let is_large = rect.height > small;
    let radius = if is_large {
        on.of(18.0)
    } else {
        rect.height / 2.0
    };

    on.moving(Moving::Gliding {
        who: Glider::Island,
        along: Along::Size,
        rect,
        tint: Tint::solid(on.wear.raised),
        radius,
        lifted: Some(Lifted {
            edge: on.wear.line,
            width: on.thin(),
            reach: if is_large { on.of(26.0) } else { 0.0 },
        }),
        is_held: false,
    });
    on.moving(Moving::ClipTo(Glider::Island));
}

pub fn leave_island(on: &mut Sketch<'_>) {
    on.moving(Moving::Unclip);
}

pub fn laid_out(tabs: &Tabs, window: Rect, measure: &Measure, look: ChromeLook) -> Chrome {
    let height = measure.of(HEIGHT);
    let side = measure.of(BUTTON);
    let gap = measure.of(GAP);

    let (mut parts, right) = parts_from_the_right(
        window_parts(look).chain([Part::Settings]),
        window.width - measure.of(8.0),
        ((height - side) / 2.0).round(),
        (side, side),
        gap,
    );

    let mut chrome = Chrome {
        design: Design::Island,
        whole: Rect { height, ..window },
        body: Rect {
            y: height,
            height: (window.height - height).max(1.0),
            ..window
        },
        gap: None,
        held: None,
        strip: Rect::default(),
        tabs: Vec::new(),
        parts: Vec::new(),
    };

    if look.cover.is_some() {
        chrome.parts = parts;
        return chrome;
    }

    let inner = measure.of(INNER);
    let new = measure.of(NEW);
    let taken = window.width - right;
    let least = measure.of(LEAST_TO_MOVE_BY);

    let beside_the_tabs = 2.0 * inner + gap + new;
    let centred = (window.width - 2.0 * (taken + least) - beside_the_tabs).max(new);
    let widest = (right - 2.0 * least - beside_the_tabs).max(new);

    let widths = [
        Fullness::Whole,
        Fullness::WithoutSayings,
        Fullness::OnlyTheFocused,
    ]
    .into_iter()
    .map(|fullness| widths(tabs, fullness, look, measure))
    .find(|widths| whole(widths, gap) <= widest)
    .unwrap_or_else(|| widths(tabs, Fullness::OnlyTheFocused, look, measure));

    let all = whole(&widths, gap);
    let shown = all.min(widest);
    let width = shown + beside_the_tabs;

    let left = if shown <= centred {
        ((window.width - width) / 2.0).round()
    } else {
        ((right - width) / 2.0).round().max(least)
    };
    let island = Rect::new(left, measure.of(TOP), width, measure.of(TALL));

    let place = tabs.focused_place();
    let start = widths[..place].iter().sum::<f32>() + gap * place as f32;

    let scrolled = scrolled_to_show((start, start + widths[place]), shown, all);
    let tall = measure.of(PIP);

    let mut at = island.x + inner - scrolled;

    chrome.gap = Some(island);
    chrome.strip = Rect::new(island.x + inner, island.y, shown, island.height);
    chrome.tabs = tabs
        .open()
        .iter()
        .zip(widths)
        .map(|(tab, width)| {
            let rect = Rect::new(at.round(), island.y + inner, width, tall);

            at += width + gap;

            Placed {
                id: tab.id,
                rect,
                closing: None,
            }
        })
        .collect();

    parts.push((
        Part::OpenTab,
        Rect::new(island.right() - inner - new, island.y + inner, new, tall),
    ));
    chrome.parts = parts;
    chrome
}

fn whole(widths: &[f32], gap: f32) -> f32 {
    widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32
}

struct Written {
    title: String,
    saying: String,
    is_bold: bool,
}

fn written(
    place: usize,
    tab: &Tab,
    focused: TabId,
    fullness: Fullness,
    look: ChromeLook,
    measure: &Measure,
) -> Written {
    let state = tab.state();
    let is_focused = tab.id == focused;

    let is_named = is_focused
        || fullness != Fullness::OnlyTheFocused && (look.is_named || state == State::Waiting);
    let widest = measure.of(WIDEST_TITLE);

    let title = match (is_named, look.is_named) {
        (true, true) => measure.fitted_at_both_ends(
            &format!("{} {}", place + 1, tab.name().whole),
            widest,
            is_focused,
        ),

        (true, false) => measure.fitted_at_both_ends(&tab.name().whole, widest, is_focused),
        (false, _) => String::new(),
    };
    let saying = match state {
        State::Running(percent) => format!("{percent}%"),

        _ if is_focused && fullness == Fullness::Whole && !look.is_named => {
            measure.fitted_in(Size::Small, tab.says(), measure.of(WIDEST_SAYING))
        }

        _ => String::new(),
    };

    Written {
        title,
        saying,
        is_bold: is_focused,
    }
}

fn widths(tabs: &Tabs, fullness: Fullness, look: ChromeLook, measure: &Measure) -> Vec<f32> {
    let focused = tabs.focused().id;

    tabs.open()
        .iter()
        .enumerate()
        .map(|(place, tab)| {
            let written = written(place, tab, focused, fullness, look, measure);
            let between = measure.of(BETWEEN);

            let texts: f32 = [
                measure.width_as(Size::Plain, written.is_bold, &written.title),
                measure.width_in(Size::Small, &written.saying),
            ]
            .into_iter()
            .filter(|width| *width > 0.0)
            .map(|width| width + between)
            .sum();
            let end = if texts > 0.0 { 11.0 } else { 5.0 };

            (measure.of(5.0 + STATE + end) + texts).ceil()
        })
        .collect()
}

pub fn draw(chrome: &Chrome, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let radius = on.of(9.0);

    for (part, rect) in &chrome.parts {
        if *part != Part::OpenTab {
            super::draw_button(*part, *rect, radius, wear.ground, seen, on);
        }
    }

    on.moving(Moving::Glow {
        who: named("scrim"),
        rect: seen.window,
        tint: Tint::solid(wear.ground).faded(0.62),
        radius: 0.0,
        is_on: seen.look.cover == Some(Cover::Settings),
    });

    let Some(island) = chrome.gap else {
        return;
    };

    draw_island(island, on);
    on.enter(Entrance::Tabs, (0.0, 0.0));
    on.clip_to(Some(chrome.strip));

    let fullness = chrome.fullness(seen, on.measure);

    chrome.draw_tabs(
        seen,
        on,
        |placed, on| {
            super::lens(
                placed.rect,
                placed.rect.height / 2.0,
                Along::Across,
                wear.ground,
                chrome.is_held(placed),
                on,
            );
        },
        |place, tab, placed, on| {
            let focused = seen.tabs.focused().id;
            let written = written(place, tab, focused, fullness, seen.look, on.measure);

            draw_pip(tab, placed.rect, &written, seen, on);
        },
    );
    on.clip_to(None);

    if let Some(new) = chrome.part_rect(Part::OpenTab) {
        let is_pointed = seen.pointed == Some(Part::OpenTab);
        let (behind, colour) = if is_pointed {
            (wear.lifted, wear.text)
        } else {
            (wear.raised, wear.faint)
        };

        on.glow(Part::OpenTab, new, behind, new.height / 2.0, is_pointed);
        on.icon_within(new, 12.0, Icon::Plus, colour, behind);
    }

    on.entered();
    leave_island(on);
    draw_tip(chrome, seen, on);
}

impl Chrome {
    fn fullness(&self, seen: &Seen<'_>, measure: &Measure) -> Fullness {
        [Fullness::Whole, Fullness::WithoutSayings]
            .into_iter()
            .find(|fullness| {
                widths(seen.tabs, *fullness, seen.look, measure)
                    .iter()
                    .zip(&self.tabs)
                    .all(|(width, placed)| *width == placed.rect.width)
            })
            .unwrap_or(Fullness::OnlyTheFocused)
    }
}

fn draw_pip(tab: &Tab, rect: Rect, written: &Written, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let state = tab.state();
    let is_focused = seen.is_focused(tab);

    let behind = if is_focused {
        wear.ground
    } else if state == State::Waiting {
        mixed(wear.raised, wear.warning, 0.2)
    } else if seen.is_pointed(tab) {
        wear.lifted
    } else {
        wear.raised
    };

    on.glow(
        Part::Tab(tab.id),
        rect,
        behind,
        rect.height / 2.0,
        !is_focused && behind != wear.raised,
    );

    let glyph = Rect::new(rect.x + on.of(5.0), rect.y, on.of(STATE), rect.height);
    let between = on.of(BETWEEN);

    let mut left = glyph.right() + between;

    draw_state(state, glyph, behind, on);

    let title = Ink::of(wear.text, behind).bold_if(written.is_bold);
    let saying = Ink::of(wear.faint, behind).small();

    for (text, ink) in [(&written.title, title), (&written.saying, saying)] {
        if text.is_empty() {
            continue;
        }

        let room = Rect {
            x: left,
            width: (rect.right() - left).max(0.0),
            ..rect
        };

        left += on.left(room, text, ink) + between;
    }
}

fn draw_tip(chrome: &Chrome, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let pointed = chrome
        .placed(seen.tabs)
        .find(|(tab, _)| seen.is_pointed(tab) && !seen.is_focused(tab) && !seen.look.is_named);

    let Some((tab, placed)) = pointed else {
        return;
    };

    let aside = on.of(11.0);
    let line = on.measure.plain.height;
    let title = on
        .measure
        .fitted_at_both_ends(&tab.name().whole, on.of(360.0), false);
    let widest = on
        .measure
        .width_of(&title)
        .max(on.measure.width_in(Size::Small, tab.says()));

    let width = (widest + 2.0 * aside).min(seen.window.width).ceil();
    let height = if tab.says().is_empty() {
        line + on.of(10.0)
    } else {
        2.0 * line + on.of(10.0)
    };
    let middle = placed.rect.x + placed.rect.width / 2.0;

    let left = (middle - width / 2.0)
        .min(seen.window.width - width - on.of(8.0))
        .max(on.of(8.0))
        .round();
    let tip = Rect::new(left, on.of(HEIGHT), width, height);
    let row = |place: f32| {
        Rect::new(
            tip.x + aside,
            tip.y + tip.height / 2.0 - line * if tab.says().is_empty() { 0.5 } else { 1.0 }
                + line * place,
            tip.width - 2.0 * aside,
            line,
        )
    };

    on.enter(Entrance::Tip(tab.id), (0.0, -6.0));
    on.card(tip, wear.raised, on.of(9.0));
    on.left(row(0.0), &title, Ink::of(wear.text, wear.raised));
    on.left(
        row(1.0),
        tab.says(),
        Ink::of(wear.faint, wear.raised).small(),
    );
    on.entered();
}
