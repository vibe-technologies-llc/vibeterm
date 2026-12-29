use vibeterm_config::Design;
use vibeterm_core::Rgb;
use vibeterm_theme::Theme;

use super::{
    Doing, Hit, Told,
    fields::{Control, Field},
    page::{Item, PRESS_THE_KEYS},
};
use crate::{
    Along, Gaps, Glider, Icon, Ink, Measure, Moving, Rect, Shape, Size, Sketch, Tint, Wear,
    keycaps::draw_chords, mixed, overlay::draw_field, sketch::named,
};

pub const FAMILIES_SHOWN: usize = 4;

#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub design: Design,
    pub ground: Rgb,
    pub inset: Rgb,
    pub radius: f32,
    pub size: Size,
    pub is_slid: bool,
}

impl Style {
    pub fn of(design: Design, wear: &Wear, measure: &Measure) -> Self {
        let (ground, inset) = match design {
            Design::Rail => (wear.ground, wear.raised),
            Design::Hairline => (wear.lifted, wear.bar),
            Design::Beside | Design::Ledger => (wear.bar, wear.raised),
            Design::Island => (wear.ground, mixed(wear.ground, wear.text, 0.09)),
        };

        Self {
            design,
            ground,
            inset,
            radius: if design == Design::Ledger {
                0.0
            } else {
                measure.of(7.0)
            },
            size: if design == Design::Beside {
                Size::Small
            } else {
                Size::Plain
            },
            is_slid: false,
        }
    }

    fn is_square(&self) -> bool {
        self.design == Design::Ledger
    }
}

pub fn is_pictured(field: &Field, design: Design) -> bool {
    match &field.control {
        Control::Designs(_) => true,
        Control::Choice(..) => design == Design::Island,
        Control::Switch { .. } => design == Design::Island && field.key == "font.ligatures",
        _ => false,
    }
}

pub fn options_in(field: &Field, rect: Rect, design: Design, measure: &Measure) -> Vec<Rect> {
    let count = match &field.control {
        Control::Choice(options, _) => options.len(),
        Control::Designs(_) => Design::ALL.len(),
        Control::Switch { .. } if is_pictured(field, design) => 2,
        _ => return Vec::new(),
    };
    let gap = match (is_pictured(field, design), design) {
        (true, Design::Island) => measure.of(8.0),
        (true, _) => measure.of(6.0),
        (false, _) => 0.0,
    };

    let each = (rect.width + gap) / count as f32 - gap;

    (0..count)
        .map(|place| {
            let left = (rect.x + (each + gap) * place as f32).round();
            let right = (rect.x + (each + gap) * place as f32 + each).round();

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
    let told = measure.width_of("100 %") + measure.of(18.0);
    let tall = measure.of(4.0);

    Rect::new(
        rect.x,
        rect.y + ((rect.height - tall) / 2.0).round(),
        (rect.width - told).max(1.0),
        tall,
    )
}

pub fn families_in(field: &Field, rect: Rect, design: Design) -> Vec<(usize, Rect)> {
    let Control::Pick(options, chosen) = &field.control else {
        return Vec::new();
    };

    if design != Design::Island {
        return Vec::new();
    }

    let place = options
        .iter()
        .position(|option| option == chosen)
        .unwrap_or(0);
    let first = place
        .saturating_sub(1)
        .min(options.len().saturating_sub(FAMILIES_SHOWN));
    let tall = (rect.height / FAMILIES_SHOWN as f32).floor();

    (first..options.len())
        .take(FAMILIES_SHOWN)
        .enumerate()
        .map(|(nth, place)| {
            (
                place,
                Rect {
                    y: rect.y + tall * nth as f32,
                    height: tall,
                    ..rect
                },
            )
        })
        .collect()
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

    if is_pictured(field, style.design) {
        super::pictures::draw_options(field, rect, hover, style, on);
        return;
    }

    match &field.control {
        Control::Switch { is_on, .. } => draw_switch(&field.key, *is_on, rect, style, on),

        Control::Choice(options, chosen) => {
            draw_choice(field, options, *chosen, rect, hover, style, on);
        }

        Control::Number { is_slid: true, .. } => {
            draw_slider(&field.key, &field.control, rect, style, on);
        }

        Control::Number { unit, .. } => {
            let (less, more) = steps(rect);
            let is_large = style.design == Design::Island && field.key == "font.size";
            let radius = if is_large {
                rect.height / 2.0
            } else {
                style.radius
            };

            if !is_large {
                on.fill(rect, style.inset, radius);
            }

            for (part, icon, is_pointed) in [
                (less, Icon::Minus, matches!(hover, Some(Hit::Less(_)))),
                (more, Icon::Plus, matches!(hover, Some(Hit::More(_)))),
            ] {
                let (behind, colour) = if is_pointed {
                    (on.wear.lifted, on.wear.text)
                } else if is_large {
                    (style.inset, on.wear.text)
                } else {
                    (style.inset, on.wear.faint)
                };

                if is_large {
                    on.fill(part, style.inset, radius);
                }

                on.glow((icon, &field.key), part, behind, radius, is_pointed);
                on.icon_within(
                    part,
                    if is_large { 14.0 } else { 12.0 },
                    icon,
                    colour,
                    behind,
                );
            }

            let middle = Rect {
                x: less.right(),
                width: more.x - less.right(),
                ..rect
            };

            if is_large {
                draw_large_number(&field.control, unit, middle, style, on);
            } else {
                on.middle(
                    middle,
                    &field.control.shown(),
                    Ink::of(on.wear.text, style.inset),
                );
            }
        }

        Control::Pick(options, chosen) => {
            let families = families_in(field, rect, style.design);

            if !families.is_empty() {
                draw_families(options, chosen, &families, hover, style, on);
                return;
            }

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

        Control::Designs(_) | Control::Themes(_) => {}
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
        let left = if style.design == Design::Ledger {
            rect.x
        } else {
            rect.right() - width
        };

        let asked = Rect {
            x: left,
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

    let behind = if style.design == Design::Hairline && ground == wear.lifted {
        wear.bar
    } else {
        wear.lifted
    };

    draw_chords(
        chords,
        padded(rect, on.of(4.0)),
        behind,
        if style.is_square() { 0.0 } else { on.of(4.0) },
        on,
    );
}

fn draw_switch(key: &str, is_on: bool, rect: Rect, style: &Style, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let gap = on.of(3.0);
    let side = rect.height - 2.0 * gap;

    let knob = if is_on { wear.on_accent } else { wear.ground };
    let left = if is_on {
        rect.right() - gap - side
    } else {
        rect.x + gap
    };
    let (round, small) = if style.is_square() {
        (0.0, 0.0)
    } else {
        (rect.height / 2.0, side / 2.0)
    };

    on.fill(rect, wear.off, round);
    on.glow(("track", key), rect, wear.accent, round, is_on);
    on.gliding(
        thumb_of(key),
        Along::Across,
        Rect::new(left, rect.y + gap, side, side),
        knob,
        small,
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
    let parts = options_in(field, rect, style.design, on.measure);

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

        on.middle(part, name, ink.sized(style.size));
    }
}

fn draw_slider(key: &str, control: &Control, rect: Rect, style: &Style, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let track = track_of(rect, on.measure);
    let share = control.share();

    let done = (track.width * share).round();

    if style.is_square() {
        let tall = on.of(10.0);
        let track = Rect {
            y: rect.y + ((rect.height - tall) / 2.0).round(),
            height: tall,
            ..track
        };
        let gaps = Some(Gaps {
            shown: on.of(6.0),
            step: on.of(8.0),
        });

        for (width, colour) in [(track.width, wear.off), (done, wear.accent)] {
            on.shapes.push(Shape::Light {
                rect: Rect { width, ..track },
                tint: Tint::solid(colour),
                radius: 0.0,
                middle: 0.0,
                reach: 0.0,
                gaps,
            });
        }
    } else {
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
                lifted: None,
                is_held: style.is_slid,
            });
        }
    }

    on.right(rect, &control.shown(), Ink::of(wear.text, style.ground));
}

fn draw_large_number(
    control: &Control,
    unit: &str,
    within: Rect,
    style: &Style,
    on: &mut Sketch<'_>,
) {
    let Control::Number { value, .. } = control else {
        return;
    };
    let wear = *on.wear;
    let told = value.to_string();
    let size = if on.measure.width_in(Size::Huge, &told) + on.of(30.0) < within.width {
        Size::Huge
    } else {
        Size::Large
    };

    let gap = on.of(5.0);
    let width = on.measure.width_in(size, &told);

    let whole = width + gap + on.measure.width_of(unit);
    let left = (within.x + (within.width - whole) / 2.0).round();
    let letters = on.measure.letters(size);
    let top = letters.top_within(within.y, within.height);

    let baseline = top + letters.baseline;

    on.write(
        left,
        top,
        &told,
        Ink::of(wear.text, style.ground).sized(size),
    );
    on.write(
        left + width + gap,
        baseline - on.measure.plain.baseline,
        unit,
        Ink::of(wear.faint, style.ground),
    );
}

fn draw_families(
    options: &[String],
    chosen: &str,
    families: &[(usize, Rect)],
    hover: Option<Hit>,
    style: &Style,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let radius = on.of(7.0);
    let aside = on.of(9.0);

    for (place, rect) in families {
        let name = &options[*place];
        let wide = Rect {
            x: rect.x - aside,
            width: rect.width + 2.0 * aside,
            ..*rect
        };
        let is_pointed = matches!(hover, Some(Hit::Family(_, family)) if family == *place);

        let ink = if name == chosen {
            on.gliding(
                Glider::Of(named("family")),
                Along::Down,
                wide,
                wear.accent,
                radius,
            );
            Ink::of(wear.on_accent, wear.accent)
        } else if is_pointed {
            Ink::of(wear.text, style.inset)
        } else {
            Ink::of(wear.text, style.ground)
        };

        on.glow(
            ("family", name),
            wide,
            style.inset,
            radius,
            is_pointed && name != chosen,
        );
        on.left(*rect, name, ink);
    }
}

pub fn worn_when(name: &str, told: &Told<'_>) -> Option<&'static str> {
    let theme = &told.config.theme;

    match theme.follows_the_desktop() {
        true if name == theme.named(true) => Some("night"),
        true if name == theme.named(false) => Some("day"),
        false if name == theme.named(told.is_dark) => Some("worn"),
        _ => None,
    }
}

fn swatches(theme: &Theme) -> impl Iterator<Item = (f32, Rgb)> {
    (0..6_u8).map(|place| (f32::from(place), theme.normal[usize::from(place) + 1]))
}

pub fn draw_theme(
    (name, theme): (&str, &Theme),
    rect: Rect,
    is_focused: bool,
    is_pointed: bool,
    told: &Told<'_>,
    style: &Style,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let when = worn_when(name, told);
    let ground = theme.background;
    let ink = Ink::of(theme.foreground, ground);

    if matches!(style.design, Design::Hairline | Design::Ledger) {
        draw_theme_in_a_line((name, theme), rect, is_focused, is_pointed, when, style, on);
        return;
    }

    let radius = on.of(if style.design == Design::Beside {
        7.0
    } else {
        10.0
    });
    let aside = on.of(if style.design == Design::Beside {
        10.0
    } else {
        12.0
    });
    let inner = padded(rect, aside);

    on.fill(rect, ground, radius);

    if style.design == Design::Beside {
        let line = on.measure.small.height;
        let chip = on.of(4.0);
        let gap = on.of(3.0);

        let top = (rect.y + (rect.height - line - gap - chip) / 2.0).round();
        let told_width = on.measure.width_in(Size::Small, "night") + on.of(4.0);
        let name_width = if when.is_some() {
            inner.width - told_width
        } else {
            inner.width
        };

        on.left(Rect::new(inner.x, top, name_width, line), name, ink.small());

        for (place, colour) in swatches(theme) {
            on.fill(
                Rect::new(
                    inner.x + on.of(15.0) * place,
                    top + line + gap,
                    on.of(12.0),
                    chip,
                ),
                colour,
                chip / 2.0,
            );
        }

        if let Some(when) = when.filter(|_| !is_pointed) {
            on.right(inner, when, ink.small());
        }
    } else {
        draw_theme_whole((name, theme), rect, inner, style, on);
    }

    let (edge, thick) = if when.is_some() {
        (wear.accent, on.of(2.0).max(1.0))
    } else {
        (mixed(ground, theme.foreground, 0.16), on.thin())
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

fn draw_theme_whole(
    (name, theme): (&str, &Theme),
    rect: Rect,
    inner: Rect,
    style: &Style,
    on: &mut Sketch<'_>,
) {
    let ground = theme.background;
    let is_island = style.design == Design::Island;
    let line = on.measure.code.height;
    let width = on.measure.code.width;
    let top = rect.y + on.of(if is_island { 24.0 } else { 10.0 });

    if is_island {
        let cap = Rect::new(rect.x, rect.y + on.of(8.0), rect.width, on.of(8.0));

        on.fill(
            cap.centered(on.of(44.0), on.of(8.0)),
            mixed(ground, theme.foreground, 0.2),
            on.of(4.0),
        );
    }

    let words: &[(f32, &str, Rgb)] = if is_island {
        &[
            (0.0, "run.sh", theme.normal[2]),
            (7.0, "error", theme.normal[1]),
        ]
    } else {
        &[
            (0.0, "~", theme.normal[4]),
            (2.0, "run.sh", theme.normal[2]),
            (9.0, "error", theme.normal[1]),
        ]
    };

    for (column, word, colour) in words {
        on.left(
            Rect::new(inner.x + column * width, top, inner.width, line),
            word,
            Ink::of(*colour, ground).sized(Size::Code),
        );
    }

    for (place, colour) in swatches(theme) {
        let (wide, tall, step) = if is_island {
            (9.0, 9.0, 14.0)
        } else {
            (14.0, 5.0, 18.0)
        };
        let tall = on.of(tall);

        on.fill(
            Rect::new(
                inner.x + on.of(step) * place,
                top + line + on.of(6.0),
                on.of(wide),
                tall,
            ),
            colour,
            (tall / 2.0).round(),
        );
    }

    on.left(
        Rect::new(
            inner.x,
            rect.bottom() - line - on.of(9.0),
            inner.width,
            line,
        ),
        name,
        Ink::of(theme.foreground, ground).small(),
    );
}

fn draw_theme_in_a_line(
    (name, theme): (&str, &Theme),
    rect: Rect,
    is_focused: bool,
    is_pointed: bool,
    when: Option<&str>,
    style: &Style,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let ground = if style.design == Design::Ledger {
        wear.ground
    } else {
        wear.bar
    };

    let behind = if is_focused {
        wear.lifted
    } else if is_pointed {
        mixed(ground, wear.text, 0.06)
    } else {
        ground
    };

    on.glow(
        ("theme", name),
        rect,
        behind,
        style.radius,
        behind != ground,
    );

    let faint = Ink::of(wear.faint, behind);
    let wide = on.of(16.0);
    let tall = on.of(12.0);
    let top = rect.y + ((rect.height - tall) / 2.0).round();

    if style.design == Design::Ledger {
        if is_focused {
            on.fill(
                Rect {
                    width: on.of(3.0),
                    ..rect
                },
                wear.accent,
                0.0,
            );
        }

        let (names, values) = ledger_columns(rect, on.measure);
        let indent = 2.0 * on.measure.plain.width;

        on.left(
            Rect {
                x: names.x + indent,
                width: names.width - indent,
                ..names
            },
            name,
            Ink::of(wear.text, behind),
        );

        for (place, colour) in swatches(theme) {
            on.fill(
                Rect::new(values.x + wide * place, top, wide, tall),
                colour,
                0.0,
            );
        }

        if let Some(when) = when {
            let left = values.x + wide * 6.0 + on.of(12.0);

            on.left(
                Rect {
                    x: left,
                    width: (values.right() - left).max(0.0),
                    ..values
                },
                &worn_in_words(when).to_lowercase(),
                faint,
            );
        }
    } else {
        let face = Rect::new(
            rect.x + on.of(2.0),
            rect.y + on.of(2.0),
            on.of(210.0),
            rect.height - on.of(4.0),
        );
        let step = wide + on.of(3.0);
        let first = rect.right() - on.of(10.0) - step * 6.0 + on.of(3.0);

        on.fill(face, theme.background, on.of(5.0));
        on.border(face, wear.line, on.of(5.0), on.thin());
        on.left(
            padded(face, on.of(8.0)),
            name,
            Ink::of(theme.foreground, theme.background),
        );

        for (place, colour) in swatches(theme) {
            on.fill(
                Rect::new(first + step * place, top, wide, tall),
                colour,
                on.of(2.0),
            );
        }

        if let Some(when) = when {
            let left = face.right() + on.of(8.0);

            on.right(
                Rect {
                    x: left,
                    width: (first - on.of(8.0) - left).max(0.0),
                    ..rect
                },
                worn_in_words(when),
                faint,
            );
        }
    }
}

fn worn_in_words(when: &str) -> &'static str {
    match when {
        "night" => "Worn by night",
        "day" => "Worn by day",
        _ => "Worn",
    }
}

pub fn ledger_columns(row: Rect, measure: &Measure) -> (Rect, Rect) {
    let left = row.x + measure.of(24.0) + measure.of(6.0);
    let letters = 29.0 * measure.plain.width;

    let names = letters.min((row.right() - left) * 0.55).floor();
    let values = left + names + measure.of(6.0);

    (
        Rect {
            x: left,
            width: names,
            ..row
        },
        Rect {
            x: values,
            width: (row.right() - measure.of(12.0) - values).max(0.0),
            ..row
        },
    )
}

pub fn copy_in(card: Rect, measure: &Measure) -> Rect {
    let side = measure.of(26.0);
    let aside = measure.of(5.0);

    Rect::new(card.right() - side - aside, card.y + aside, side, side)
}

pub fn can_copy_at(card: Rect, design: Design, measure: &Measure) -> Option<Rect> {
    (!matches!(design, Design::Hairline | Design::Ledger)).then(|| copy_in(card, measure))
}
