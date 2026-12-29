use vibeterm_core::Rgb;
use vibeterm_theme::Theme;

use super::{
    Doing, Hit, Told,
    fields::{Control, Field},
    page::{Item, PRESS_THE_KEYS},
};
use crate::{
    Along, Glider, Icon, Ink, Measure, Moving, Rect, Size, Sketch, Tint, Wear,
    keycaps::draw_chords, mixed, overlay::draw_field, sketch::named,
};

#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub ground: Rgb,
    pub inset: Rgb,
    pub radius: f32,
    pub is_slid: bool,
}

impl Style {
    pub fn of(wear: &Wear, measure: &Measure) -> Self {
        Self {
            ground: wear.ground,
            inset: wear.raised,
            radius: measure.of(7.0),
            is_slid: false,
        }
    }
}

pub fn options_in(field: &Field, rect: Rect) -> Vec<Rect> {
    let Control::Choice(options, _) = &field.control else {
        return Vec::new();
    };
    let count = options.len();
    let each = rect.width / count as f32;

    (0..count)
        .map(|place| {
            let left = (rect.x + each * place as f32).round();
            let right = (rect.x + each * (place + 1) as f32).round();

            Rect {
                x: left,
                width: right - left,
                ..rect
            }
        })
        .collect()
}

pub fn steps(rect: Rect) -> (Rect, Rect) {
    let side = rect.height;

    (
        Rect::new(rect.x, rect.y, side, side),
        Rect::new(rect.right() - side, rect.y, side, side),
    )
}

pub fn track_of(rect: Rect, measure: &Measure) -> Rect {
    let told = measure.width_of("100.5 pt") + measure.of(18.0);
    let tall = measure.of(4.0);

    Rect::new(
        rect.x,
        rect.y + ((rect.height - tall) / 2.0).round(),
        (rect.width - told).max(1.0),
        tall,
    )
}

fn thumb_of(key: &str) -> Glider {
    Glider::Of(named(("thumb", key)))
}

pub fn draw_undo(key: &str, rect: Rect, ground: Rgb, is_pointed: bool, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let (behind, colour) = if is_pointed {
        (mixed(ground, wear.text, 0.14), wear.text)
    } else {
        (ground, wear.faint)
    };

    on.glow(("undo", key), rect, behind, on.of(6.0), is_pointed);
    on.icon_within(rect, 13.0, Icon::Undo, colour, behind);
}

pub fn draw_control(
    field: &Field,
    item: &Item,
    doing: Option<&Doing>,
    hover: Option<Hit>,
    style: &Style,
    on: &mut Sketch<'_>,
) {
    let rect = item.control;

    match &field.control {
        Control::Switch { is_on, .. } => draw_switch(&field.key, *is_on, rect, on),

        Control::Choice(options, chosen) => {
            draw_choice(field, options, *chosen, rect, hover, style, on);
        }

        Control::Number { is_slid: true, .. } => {
            draw_slider(&field.key, &field.control, rect, style, on);
        }

        Control::Number { .. } => {
            let (less, more) = steps(rect);

            on.fill(rect, style.inset, style.radius);

            for (part, icon, is_pointed) in [
                (less, Icon::Minus, matches!(hover, Some(Hit::Less(_)))),
                (more, Icon::Plus, matches!(hover, Some(Hit::More(_)))),
            ] {
                let (behind, colour) = if is_pointed {
                    (on.wear.lifted, on.wear.text)
                } else {
                    (style.inset, on.wear.faint)
                };

                on.glow((icon, &field.key), part, behind, style.radius, is_pointed);
                on.icon_within(part, 12.0, icon, colour, behind);
            }

            on.middle(
                Rect {
                    x: less.right(),
                    width: more.x - less.right(),
                    ..rect
                },
                &field.control.shown(),
                Ink::of(on.wear.text, style.inset),
            );
        }

        Control::Pick(_, chosen) => {
            let inner = padded(rect, on.of(10.0));
            let icon = on.of(12.0);
            let wear = *on.wear;

            on.fill(rect, style.inset, style.radius);
            on.left(
                Rect {
                    width: (inner.width - icon - on.of(6.0)).max(0.0),
                    ..inner
                },
                chosen,
                Ink::of(wear.text, style.inset),
            );
            on.icon_within(
                Rect {
                    x: inner.right() - icon,
                    width: icon,
                    ..rect
                },
                12.0,
                Icon::Down,
                wear.faint,
                style.inset,
            );
        }

        Control::Text(text, unless_said) => {
            let inner = padded(rect, on.of(10.0));
            let wear = *on.wear;

            on.fill(rect, style.inset, style.radius);

            match doing {
                Some(Doing::Text { key, field: typed }) if *key == field.key => {
                    draw_field(typed, inner, unless_said, true, style.inset, on);
                }

                _ if text.is_empty() => {
                    on.left(inner, unless_said, Ink::of(wear.faint, style.inset));
                }

                _ => {
                    let fitted = on.measure.fitted_at_both_ends(text, inner.width, false);

                    on.left(inner, &fitted, Ink::of(wear.text, style.inset));
                }
            }
        }

        Control::Chords(chords) => {
            let is_waiting = matches!(doing, Some(Doing::Chord { key }) if *key == field.key);
            let chords: Vec<String> = chords.iter().map(ToString::to_string).collect();

            on.glow(
                ("bound", &field.key),
                rect,
                style.inset,
                style.radius,
                hover.is_some() && !is_waiting,
            );
            draw_bound(&chords, is_waiting, rect, hover.is_some(), style, on);
        }

        Control::Themes(_) => {}
    }
}

fn padded(rect: Rect, aside: f32) -> Rect {
    Rect {
        x: rect.x + aside,
        width: (rect.width - 2.0 * aside).max(0.0),
        ..rect
    }
}

fn draw_bound(
    chords: &[String],
    is_waiting: bool,
    rect: Rect,
    is_pointed: bool,
    style: &Style,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;

    if is_waiting {
        let width = on.measure.width_of(PRESS_THE_KEYS) + on.of(18.0);
        let asked = Rect {
            x: rect.right() - width,
            width,
            ..rect
        };

        on.fill(asked, wear.accent, style.radius);
        on.middle(asked, PRESS_THE_KEYS, Ink::of(wear.on_accent, wear.accent));
        return;
    }

    let ground = if is_pointed {
        style.inset
    } else {
        style.ground
    };

    if chords.is_empty() {
        on.right(
            padded(rect, on.of(4.0)),
            "none",
            Ink::of(wear.faint, ground).small(),
        );
        return;
    }

    draw_chords(
        chords,
        padded(rect, on.of(4.0)),
        wear.lifted,
        on.of(4.0),
        on,
    );
}

fn draw_switch(key: &str, is_on: bool, rect: Rect, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let gap = on.of(3.0);
    let side = rect.height - 2.0 * gap;

    let knob = if is_on { wear.on_accent } else { wear.ground };
    let left = if is_on {
        rect.right() - gap - side
    } else {
        rect.x + gap
    };
    let round = rect.height / 2.0;

    on.fill(rect, wear.off, round);
    on.glow(("track", key), rect, wear.accent, round, is_on);
    on.gliding(
        thumb_of(key),
        Along::Across,
        Rect::new(left, rect.y + gap, side, side),
        knob,
        side / 2.0,
    );
}

fn draw_choice(
    field: &Field,
    options: &[(&'static str, vibeterm_config::Said)],
    chosen: usize,
    rect: Rect,
    hover: Option<Hit>,
    style: &Style,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let parts = options_in(field, rect);

    on.fill(rect, style.inset, style.radius);
    on.gliding(
        thumb_of(&field.key),
        Along::Across,
        parts[chosen],
        wear.accent,
        style.radius,
    );

    for (place, ((name, _), part)) in options.iter().zip(parts).enumerate() {
        let is_pointed = matches!(hover, Some(Hit::Option(_, option)) if option == place);

        let ink = if place == chosen {
            Ink::of(wear.on_accent, wear.accent)
        } else if is_pointed {
            Ink::of(wear.text, style.inset)
        } else {
            Ink::of(wear.faint, style.inset)
        };

        on.middle(part, name, ink.small());
    }
}

fn draw_slider(key: &str, control: &Control, rect: Rect, style: &Style, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let track = track_of(rect, on.measure);
    let share = control.share();

    let done = (track.width * share).round();

    let round = track.height / 2.0;
    let side = on.of(16.0);
    let knob = Rect::new(
        (track.x + done - side / 2.0).round(),
        track.y + ((track.height - side) / 2.0).round(),
        side,
        side,
    );

    on.fill(track, wear.off, round);

    let filled = Rect {
        width: done,
        ..track
    };
    let inner = knob.inset(on.of(3.0));

    for (part, rect, colour, radius) in [
        ("filled", filled, wear.accent, round),
        ("knob", knob, wear.accent, side / 2.0),
        ("inner", inner, style.ground, inner.width / 2.0),
    ] {
        on.moving(Moving::Gliding {
            who: Glider::Of(named((part, key))),
            along: Along::Across,
            rect,
            tint: Tint::solid(colour),
            radius,
            is_held: style.is_slid,
        });
    }

    on.right(rect, &control.shown(), Ink::of(wear.text, style.ground));
}

pub fn worn_when(name: &str, told: &Told<'_>) -> Option<&'static str> {
    let theme = &told.config.theme;

    match theme.follows_the_desktop() {
        true if name == theme.named(true) => Some("night"),
        true if name == theme.named(false) => Some("day"),
        false if name == theme.named(told.is_dark) => Some("in use"),
        _ => None,
    }
}

pub fn draw_theme(
    (name, theme): (&str, &Theme),
    rect: Rect,
    is_focused: bool,
    is_pointed: bool,
    told: &Told<'_>,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let when = worn_when(name, told);
    let ground = theme.background;
    let ink = Ink::of(theme.foreground, ground);

    let radius = on.of(9.0);
    let inner = padded(rect, on.of(12.0));
    let line = on.measure.code.height;
    let letter = on.measure.code.width;
    let foot = on.measure.small.height;

    let spare = rect.height - 2.0 * line - foot;
    let top = (rect.y + spare * 0.36).round();
    let below = rect.bottom() - foot - (spare * 0.3).round();

    let words = [
        (0, 0.0, "~", theme.normal[2]),
        (0, 2.0, "> cargo test", theme.foreground),
        (1, 0.0, "error", theme.normal[1]),
        (1, 5.0, ":", theme.foreground),
        (1, 7.0, "\"moved\"", theme.normal[3]),
        (1, 15.0, "main", theme.normal[4]),
    ];

    on.fill(rect, ground, radius);

    for (row, column, word, colour) in words {
        let left = inner.x + letter * column;

        on.left(
            Rect::new(
                left,
                top + line * row as f32,
                (inner.right() - left).max(0.0),
                line,
            ),
            word,
            Ink::of(colour, ground).sized(Size::Code),
        );
    }

    let told_width = when.map_or(0.0, |when| {
        on.right(
            Rect::new(inner.x, below, inner.width, foot),
            when,
            ink.small(),
        ) + on.of(8.0)
    });

    on.left(
        Rect::new(inner.x, below, inner.width - told_width, foot),
        name,
        ink.small(),
    );

    let (edge, thick) = if when.is_some() {
        (wear.accent, on.of(2.0).max(1.0))
    } else {
        let strength = if is_pointed { 0.5 } else { 0.16 };

        (mixed(ground, theme.foreground, strength), on.thin())
    };

    on.border(rect, edge, radius, thick);

    if is_pointed {
        on.icon_within(
            copy_in(rect, on.measure),
            13.0,
            Icon::Copy,
            theme.foreground,
            ground,
        );
    }

    if is_focused {
        on.ring(Glider::Ring, rect, radius);
    }
}

pub fn copy_in(card: Rect, measure: &Measure) -> Rect {
    let side = measure.of(26.0);
    let aside = measure.of(5.0);

    Rect::new(card.right() - side - aside, card.y + aside, side, side)
}
