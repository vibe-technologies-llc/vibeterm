use vibeterm_config::Design;

use super::{
    Chrome, ChromeLook, Cover, Part, Placed, STATE, Seen, draw_closing, draw_state, lens,
    parts_from_the_right, scrolled_to_show, window_parts,
};
use crate::{
    Along, Coming, Entrance, Glider, Icon, Ink, Measure, Rect, Sketch, State, Tab, TabId, Tabs,
    keycaps::{draw_chords, width_of_chords},
    mixed,
    sketch::named,
};

const WIDTH: f32 = 240.0;
const THIN: f32 = 118.0;
const THIN_IN_SETTINGS: f32 = 200.0;
const NARROW: f32 = 860.0;
const TOP: f32 = 44.0;
const BUTTON: f32 = 28.0;
const ASIDE: f32 = 8.0;
const ENTRY: f32 = 54.0;
const GAP: f32 = 2.0;
const NEW: f32 = 34.0;
const SEARCH: f32 = 74.0;
const QUESTION: f32 = 100.0;
const CALL: f32 = 38.0;
const WATCHED: f32 = 28.0;
const TITLE: f32 = 20.0;
const UNDER: f32 = 18.0;

pub fn width_beside(terminal: f32, measure: &Measure) -> f32 {
    if terminal + measure.of(WIDTH) < measure.of(NARROW) {
        measure.of(THIN)
    } else {
        measure.of(WIDTH)
    }
}

fn is_thin(chrome: &Chrome, measure: &Measure) -> bool {
    chrome.whole.width < measure.of(THIN_IN_SETTINGS)
}

pub fn laid_out(tabs: &Tabs, window: Rect, measure: &Measure, look: ChromeLook) -> Chrome {
    let is_in_settings = look.cover == Some(Cover::Settings);
    let is_narrow = window.width < measure.of(NARROW);
    let is_asked = matches!(look.cover, Some(Cover::Question(_) | Cover::Search));

    let width = measure
        .of(match (is_narrow, is_in_settings || is_asked) {
            (false, _) => WIDTH,
            (true, true) => THIN_IN_SETTINGS,
            (true, false) => THIN,
        })
        .min((window.width / 2.0).round());
    let kept = if is_narrow && is_asked {
        measure.of(THIN).min(width)
    } else {
        width
    };

    let whole = Rect {
        x: window.width - width,
        width,
        ..window
    };
    let body = Rect {
        width: window.width - kept,
        ..window
    };

    let aside = measure.of(6.0);
    let button = measure
        .of(BUTTON)
        .min(((width - 2.0 * aside) / 4.0).floor());
    let top = measure.of(ASIDE);

    let (mut parts, _) = parts_from_the_right(
        window_parts(look),
        window.width - aside,
        top,
        (button, measure.of(BUTTON)),
        0.0,
    );

    parts.push((
        Part::Settings,
        Rect::new(whole.x + aside, top, button, measure.of(BUTTON)),
    ));

    let mut chrome = Chrome {
        design: Design::Rail,
        whole,
        body,
        gap: None,
        held: None,
        strip: Rect::default(),
        tabs: Vec::new(),
        parts,
    };

    if is_in_settings {
        chrome.watch(tabs, measure);
    } else {
        chrome.list(tabs, measure, look);
    }

    chrome
}

impl Chrome {
    fn watch(&mut self, tabs: &Tabs, measure: &Measure) {
        let whole = self.whole;
        let side = measure.of(WATCHED);
        let gap = measure.of(4.0);
        let aside = measure.of(ASIDE);

        let across = (((whole.width - 2.0 * aside + gap) / (side + gap)) as usize).max(1);
        let down = tabs.open().len().div_ceil(across).min(3);
        let height = (side + gap) * down as f32;
        let top = whole.bottom() - height - aside;

        self.strip = Rect::new(whole.x + aside, top, whole.width - 2.0 * aside, height);

        let focused = (tabs.focused_place() / across) as f32 * (side + gap);
        let all = tabs.open().len().div_ceil(across) as f32 * (side + gap);

        let scrolled = scrolled_to_show((focused, focused + side + gap), height, all);

        self.tabs = tabs
            .open()
            .iter()
            .enumerate()
            .map(|(place, tab)| Placed {
                id: tab.id,
                rect: Rect::new(
                    self.strip.x + (place % across) as f32 * (side + gap),
                    top + (place / across) as f32 * (side + gap) - scrolled,
                    side,
                    side,
                ),
                closing: None,
            })
            .collect();
    }

    fn list(&mut self, tabs: &Tabs, measure: &Measure, look: ChromeLook) {
        let whole = self.whole;
        let aside = measure.of(ASIDE);
        let entry = entry(measure);
        let gap = measure.of(GAP);
        let mut top = whole.y + measure.of(TOP);

        if look.cover == Some(Cover::Search) {
            let height = measure.of(SEARCH);

            self.gap = Some(Rect::new(
                whole.x + aside,
                top,
                whole.width - 2.0 * aside,
                height,
            ));
            top += height + aside;
        }

        let mut bottom = whole.bottom() - aside;

        if let Some(waiting) = tabs.the_one_that_waits() {
            let tall = measure.of(CALL);
            let call = Rect::new(
                whole.x + aside,
                bottom - tall,
                whole.width - 2.0 * aside,
                tall,
            );

            self.parts.push((Part::Tab(waiting), call));
            bottom = call.y - aside;
        }

        if look.cover == Some(Cover::Message) {
            self.gap = Some(Rect::new(
                whole.x + aside,
                top,
                whole.width - 2.0 * aside,
                bottom - top,
            ));
        }

        let asked = match look.cover {
            Some(Cover::Question(about)) => Some(about),
            _ => None,
        };
        let question = asked.map_or(0.0, |_| measure.of(QUESTION));
        let mut at = top;
        let mut asked_at = None;

        if asked == Some(None) {
            asked_at = Some(at);
            at += question;
        }

        let mut placed: Vec<(TabId, f32)> = Vec::with_capacity(tabs.open().len());

        for tab in tabs.open() {
            placed.push((tab.id, at));
            at += entry + gap;

            if asked == Some(Some(tab.id)) {
                asked_at = Some(at - gap);
                at += question;
            }
        }

        let new = measure.of(NEW);
        let room = (bottom - top - new).max(entry);
        let all = at - top;
        let wanted = asked_at.map_or_else(
            || {
                let focused = placed[tabs.focused_place()].1 - top;

                (focused, focused + entry)
            },
            |asked| (asked - top - entry, asked - top + question),
        );

        let shown = all.min(room);
        let scrolled = scrolled_to_show(wanted, shown, all);

        self.strip = Rect::new(whole.x, top, whole.width, shown);
        self.tabs = placed
            .into_iter()
            .map(|(id, y)| {
                let rect = Rect::new(whole.x, y - scrolled, whole.width - aside, entry);
                let side = measure.of(22.0);

                Placed {
                    id,
                    rect,
                    closing: Some(Rect::new(
                        rect.right() - side - measure.of(6.0),
                        rect.y + measure.of(6.0),
                        side,
                        side,
                    )),
                }
            })
            .collect();

        if let Some(asked_at) = asked_at {
            self.gap = Some(Rect::new(
                whole.x,
                asked_at - scrolled,
                whole.width - aside,
                question,
            ));
        }

        self.parts.push((
            Part::OpenTab,
            Rect::new(whole.x, top + shown, whole.width - aside, new),
        ));
    }
}

fn entry(measure: &Measure) -> f32 {
    measure
        .of(ENTRY)
        .max(measure.plain.height + measure.small.height + measure.of(10.0))
}

pub fn draw(chrome: &Chrome, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let whole = chrome.whole;
    let is_in_settings = seen.look.cover == Some(Cover::Settings);

    if chrome.body.right() > whole.x {
        on.shade(whole, on.of(24.0), 0.45);
    }

    on.fill(whole, wear.bar, 0.0);

    for (part, rect) in &chrome.parts {
        match part {
            Part::OpenTab => draw_new(*rect, seen, on),
            Part::Tab(_) => draw_call(*rect, seen, on),
            part => super::draw_button(*part, *rect, on.of(7.0), wear.bar, seen, on),
        }
    }

    if is_in_settings {
        draw_watched(chrome, seen, on);
        return;
    }

    let is_thin = is_thin(chrome, on.measure);

    on.clip_to(Some(chrome.strip));

    chrome.draw_tabs(
        seen,
        on,
        |placed, on| {
            let radius = on.of(9.0);
            let joined = Rect {
                x: placed.rect.x - radius,
                width: placed.rect.width + radius,
                ..placed.rect
            };

            lens(
                joined,
                radius,
                Along::Down,
                wear.ground,
                chrome.is_held(placed),
                on,
            );
        },
        |_, tab, placed, on| draw_entry(tab, placed, is_thin, seen, on),
    );
    on.clip_to(None);
}

fn draw_entry(tab: &Tab, placed: &Placed, is_thin: bool, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let rect = placed.rect;
    let state = tab.state();
    let is_focused = seen.is_focused(tab);
    let is_pointed = seen.is_pointed(tab);

    let behind = if is_focused {
        wear.ground
    } else if is_pointed {
        mixed(wear.bar, wear.text, 0.06)
    } else {
        wear.bar
    };

    on.glow(
        Part::Tab(tab.id),
        rect,
        behind,
        on.of(9.0),
        is_pointed && !is_focused,
    );

    let title = on.of(TITLE).max(on.measure.plain.height);
    let under = on.of(UNDER).max(on.measure.small.height);

    let top = (rect.y + (rect.height - title - under) / 2.0).round();
    let left = rect.x + on.of(12.0);

    let glyph = Rect::new(left, top, on.of(STATE), title);
    let text = glyph.right() + on.of(9.0);
    let mut right = rect.right() - on.of(10.0);

    draw_state(state, glyph, behind, on);

    let ink = Ink::of(wear.text, behind).bold_if(is_focused || tab.is_marked());

    if is_thin {
        draw_in_two_lines(
            &tab.name().whole,
            Rect::new(text, rect.y, right - text + on.of(4.0), rect.height),
            ink.small(),
            on,
        );
        return;
    }

    if let Some(closing) = placed.closing.filter(|_| is_pointed) {
        draw_closing(tab, closing, behind, seen, on);
        right = closing.x - on.of(3.0);
    } else {
        let faint = Ink::of(wear.faint, behind).small();
        let told = on.right(Rect::new(text, top, right - text, title), tab.time(), faint);

        right -= if told > 0.0 { told + on.of(9.0) } else { 0.0 };
    }

    let room = (right - text).max(0.0);
    let name = on
        .measure
        .fitted_at_both_ends(&tab.name().whole, room, ink.is_bold);

    on.left(Rect::new(text, top, room, title), &name, ink);

    let below = Rect::new(text, top + title, rect.right() - on.of(10.0) - text, under);
    let taken = match (state, tab.pulse()) {
        (State::Running(percent), _) => draw_share(tab.id, percent, below, on),
        (State::Working, Some(pulse)) => draw_pulse(&pulse, below, on),
        _ => 0.0,
    };
    let colour = match state {
        State::Waiting => wear.warning,
        State::Failed => wear.danger,
        _ => wear.faint,
    };

    on.left(
        Rect {
            width: (below.width - taken).max(0.0),
            ..below
        },
        tab.says(),
        Ink::of(colour, behind).small(),
    );
}

fn draw_in_two_lines(text: &str, within: Rect, ink: Ink, on: &mut Sketch<'_>) {
    let line = on.of(17.0).max(on.measure.letters(ink.size).height);

    if on.measure.width_as(ink.size, ink.is_bold, text) <= within.width {
        on.left(within, text, ink);
        return;
    }

    let first = on
        .measure
        .start_that_fits(ink.size, ink.is_bold, text, within.width);
    let parted = first.rfind(' ').filter(|place| *place > first.len() / 3);

    let (first, rest) = text.split_at(parted.unwrap_or(first.len()));
    let top = (within.y + (within.height - 2.0 * line) / 2.0).round();

    for (y, text) in [(top, first), (top + line, rest.trim_start())] {
        on.left(
            Rect {
                y,
                height: line,
                ..within
            },
            text,
            ink,
        );
    }
}

fn draw_share(tab: TabId, percent: u8, within: Rect, on: &mut Sketch<'_>) -> f32 {
    let wear = *on.wear;
    let width = on.of(54.0);
    let tall = on.of(4.0);

    let whole = Rect::new(
        within.right() - width,
        within.y + ((within.height - tall) / 2.0).round(),
        width,
        tall,
    );

    on.fill(whole, wear.off, tall / 2.0);
    on.gliding(
        Glider::Of(named(("share", tab))),
        Along::Across,
        Rect {
            width: (width * f32::from(percent.min(100)) / 100.0).round(),
            ..whole
        },
        wear.accent,
        tall / 2.0,
    );
    width + on.of(8.0)
}

fn draw_pulse(pulse: &[u8], within: Rect, on: &mut Sketch<'_>) -> f32 {
    let wide = on.of(3.0);
    let step = wide + on.of(2.0);
    let width = step * pulse.len() as f32;
    let floor = within.bottom() - on.of(3.0);

    for (place, height) in (0..).zip(pulse) {
        let tall = on.of(f32::from(*height).clamp(1.0, 12.0));
        let left = within.right() - width + step * place as f32;

        on.fill(
            Rect::new(left, floor - tall, wide, tall),
            on.wear.accent_ink,
            (wide / 3.0).round(),
        );
    }

    width + on.of(8.0)
}

fn draw_new(rect: Rect, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let is_pointed = seen.pointed == Some(Part::OpenTab);

    let (behind, colour) = if is_pointed {
        (mixed(wear.bar, wear.text, 0.06), wear.text)
    } else {
        (wear.bar, wear.faint)
    };
    let icon = Rect::new(rect.x + on.of(12.0), rect.y, on.of(STATE), rect.height);

    on.glow(Part::OpenTab, rect, behind, on.of(9.0), is_pointed);
    on.icon_within(icon, 14.0, Icon::Plus, colour, behind);
    on.left(
        Rect {
            x: icon.right() + on.of(9.0),
            width: (rect.right() - icon.right() - on.of(12.0)).max(0.0),
            ..rect
        },
        "New tab",
        Ink::of(colour, behind),
    );
}

fn draw_call(rect: Rect, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let behind = mixed(wear.bar, wear.warning, 0.15);
    let badge = Rect::new(rect.x + on.of(10.0), rect.y, on.of(STATE), rect.height);
    let left = badge.right() + on.of(9.0);
    let told = match seen.tabs.waiting() {
        1 => "1 waits".to_owned(),
        several => format!("{several} wait"),
    };
    let chords = [seen.chord];
    let keys = Rect {
        width: rect.width - on.of(10.0),
        ..rect
    };

    let room = keys.right() - left;

    on.fill(rect, behind, on.of(9.0));
    draw_state(State::Waiting, badge, behind, on);
    on.left(
        Rect {
            x: left,
            width: room,
            ..rect
        },
        &told,
        Ink::of(wear.text, behind),
    );

    let keys_need = width_of_chords(&chords, on.measure) + on.measure.width_of(&told);

    if !seen.chord.is_empty() && keys_need + on.of(8.0) < room {
        draw_chords(&chords, keys, wear.lifted, on.of(4.0), on);
    }
}

fn draw_watched(chrome: &Chrome, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let strip = chrome.strip;

    on.fill(
        Rect::new(strip.x, strip.y - on.of(8.0), strip.width, on.thin()),
        wear.lifted,
        0.0,
    );
    on.clip_to(Some(strip));

    for (tab, placed) in chrome.placed(seen.tabs) {
        let is_pointed = seen.is_pointed(tab);
        let behind = if is_pointed { wear.lifted } else { wear.bar };

        on.come(
            Coming::from(Entrance::Watched(tab.id), (0.0, on.of(8.0)))
                .at((placed.rect.x, placed.rect.y)),
        );
        on.glow(
            Part::Tab(tab.id),
            placed.rect,
            behind,
            on.of(7.0),
            is_pointed,
        );
        draw_state(tab.state(), placed.rect, behind, on);
        on.entered();
    }

    on.clip_to(None);
}
