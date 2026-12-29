use vibeterm_config::{CursorShape, Design};
use vibeterm_core::Rgb;

use super::{
    Hit, Section, Told,
    controls::{Style, options_in},
    fields::{Control, Field},
};
use crate::{Glider, Icon, Ink, Moving, Rect, Size, Sketch, Tint, mixed, sketch::named};

type Word = (&'static str, usize);

const FOREGROUND: usize = 16;
const FAINT: usize = 17;
const SPECIMEN: [&[Word]; 3] = [
    &[
        ("fn", 5),
        (" ", FOREGROUND),
        ("main", 4),
        ("() -> Result<(), Error> {", FOREGROUND),
    ],
    &[
        ("    ", FOREGROUND),
        ("let", 5),
        (" x = &rows[0..=9]; ", FOREGROUND),
        ("// il1I| O0", FAINT),
    ],
    &[
        ("    ", FOREGROUND),
        ("if", 5),
        (" x != y && a >= b { ", FOREGROUND),
        ("\"done\"", 2),
        (" }", FOREGROUND),
    ],
];
const STOPS: [f32; 5] = [4.0, 12.0, 22.0, 8.0, 17.0];
const STEM: f32 = 4.0;

pub fn draw_specimen(within: Rect, moves: bool, told: &Told<'_>, on: &mut Sketch<'_>) {
    let theme = told.theme;
    let letters = on.measure.terminal;
    let ground = theme.background;
    let whole = letters.height * SPECIMEN.len() as f32;
    let top = (within.y + ((within.height - whole) / 2.0).max(0.0)).round();
    let across = (within.width / letters.width) as usize;

    let line = top + letters.height;
    let stops: Vec<Rect> = STOPS
        .iter()
        .take(if moves { STOPS.len() } else { 1 })
        .map(|column| {
            let left = within.x + letters.width * column;
            let thin = on.of(2.0).max(1.0);

            match told.config.cursor.shape {
                CursorShape::Block => Rect::new(left, line, letters.width, letters.height),
                CursorShape::Beam => Rect::new(left, line, thin, letters.height),

                CursorShape::Underline => {
                    Rect::new(left, line + letters.height - thin, letters.width, thin)
                }
            }
        })
        .collect();

    on.moving(Moving::Hop {
        stops,
        tint: Tint::solid(theme.cursor).faded(0.7),
        motion: told.config.cursor.motion,
    });

    for (row, words) in (0..).zip(SPECIMEN) {
        let mut column = 0;

        for (word, colour) in words {
            let left = across.saturating_sub(column);
            let shown: String = word.chars().take(left).collect();
            let colour = match *colour {
                FOREGROUND => theme.foreground,
                FAINT => on.wear.dim,
                place => theme.normal[place],
            };

            on.write(
                within.x + letters.width * column as f32,
                top + letters.height * row as f32,
                &shown,
                Ink::of(colour, ground).sized(Size::Terminal),
            );
            column += word.chars().count();
        }
    }
}

pub fn draw_window(within: Rect, told: &Told<'_>, inset: Rgb, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let config = &told.config.window;
    let columns = f32::from(config.columns.cells().get());
    let lines = f32::from(config.lines.cells().get());
    let letters = on.measure.terminal;

    let share = (columns * letters.width / (lines * letters.height)).clamp(0.4, 3.4);

    let tall = within.height - on.of(26.0);
    let wide = (tall * share).min(within.width * 0.6).round();

    let window = Rect::new(
        (within.x + (within.width - wide) / 2.0).round(),
        within.y,
        wide,
        tall,
    );
    let padding = on.of(f32::from(config.padding) * 0.8).min(tall / 3.0);

    let text = window.inset(padding);
    let step = on.of(8.0);
    let told = format!("{columns} by {lines}");

    on.fill(window, inset, on.of(9.0));
    on.border(window, wear.line, on.of(9.0), on.thin());

    let rows = (text.height / step) as usize;

    for row in 0..rows {
        let share = [0.72, 0.5, 0.9, 0.34, 0.62][row % 5];

        on.fill(
            Rect::new(
                text.x,
                text.y + step * row as f32,
                (text.width * share).round(),
                on.of(2.0).max(1.0),
            ),
            wear.off,
            0.0,
        );
    }

    on.middle(
        Rect {
            y: window.bottom(),
            height: within.bottom() - window.bottom(),
            ..within
        },
        &told,
        Ink::of(wear.faint, wear.ground).small(),
    );
}

pub fn draw_options(
    field: &Field,
    rect: Rect,
    hover: Option<Hit>,
    style: &Style,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let parts = options_in(field, rect, style.design, on.measure);
    let (names, chosen): (Vec<&str>, usize) = match &field.control {
        Control::Choice(options, chosen) => {
            (options.iter().map(|(name, _)| *name).collect(), *chosen)
        }

        Control::Switch { is_on, .. } => (vec!["Apart", "Joined"], usize::from(*is_on)),

        Control::Designs(design) => (
            vec!["Rail", "Hairline", "Beside", "Ledger", "Island"],
            Design::ALL
                .iter()
                .position(|one| one == design)
                .unwrap_or(0),
        ),

        _ => return,
    };

    let parts_of_the_choice = parts.clone();

    for (place, (name, part)) in names.into_iter().zip(parts).enumerate() {
        let is_chosen = place == chosen;
        let is_pointed = matches!(hover, Some(Hit::Option(_, option)) if option == place);
        let label = on.measure.small.height + on.of(3.0);
        let picture = Rect {
            height: part.height - label,
            ..part
        };

        let colour = if is_chosen || is_pointed {
            wear.text
        } else {
            wear.faint
        };

        if let Control::Designs(_) = field.control {
            let wide = (picture.height * 1.6).min(picture.width).round();
            let picture = picture.centered(wide, picture.height);

            draw_design(Design::ALL[place], picture, is_chosen, style, on);
            on.middle(
                Rect {
                    y: picture.bottom() + on.of(3.0),
                    height: label - on.of(3.0),
                    ..part
                },
                name,
                Ink::of(colour, style.ground).small(),
            );
            continue;
        }

        let radius = on.of(9.0);

        on.fill(part, style.inset, radius);

        draw_choice(&field.key, name, picture, style.inset, on);
        on.middle(
            Rect {
                y: picture.bottom() - on.of(5.0),
                height: label,
                ..part
            },
            name,
            Ink::of(colour, style.inset).small(),
        );
    }

    let ringed = parts_of_the_choice
        .get(chosen)
        .filter(|_| !matches!(field.control, Control::Designs(_)));

    if let Some(part) = ringed {
        on.moving(Moving::Ring {
            who: Glider::Of(named(("chosen", &field.key))),
            rect: *part,
            tint: Tint::solid(wear.accent),
            radius: on.of(9.0),
            width: on.of(2.0).max(1.0),
        });
    }
}

fn draw_design(design: Design, at: Rect, is_chosen: bool, style: &Style, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let radius = if design == Design::Ledger {
        on.thin()
    } else {
        on.of(5.0)
    };
    let part = |x: f32, y: f32, width: f32, height: f32| {
        Rect::new(
            (at.x + at.width * x).round(),
            (at.y + at.height * y).round(),
            (at.width * width).round().max(1.0),
            (at.height * height).round().max(1.0),
        )
    };
    let thin = on.of(2.0).max(1.0);
    let ground = wear.ground;

    let chrome = mixed(ground, wear.text, 0.22);
    let edge = if is_chosen { wear.accent } else { wear.off };

    on.fill(at, ground, radius);

    let text_left = if design == Design::Ledger { 0.1 } else { 0.08 };
    let widest = if design == Design::Rail { 0.5 } else { 0.8 };

    for (row, share) in (0..).zip([0.9, 0.55, 0.75]) {
        let line = part(text_left, 0.36 + 0.17 * row as f32, widest * share, 0.0);

        on.fill(
            Rect {
                height: thin,
                ..line
            },
            mixed(ground, wear.text, 0.3),
            0.0,
        );
    }

    let blob = |rect: Rect, colour: Rgb, on: &mut Sketch<'_>| {
        on.fill(rect, colour, (rect.height / 3.0).round());
    };

    match design {
        Design::Rail => {
            on.fill(part(0.68, 0.0, 0.32, 1.0), chrome, radius);

            for row in 0..3 {
                blob(
                    part(0.74, 0.22 + 0.22 * row as f32, 0.2, 0.12),
                    if row == 0 { wear.accent } else { wear.off },
                    on,
                );
            }
        }

        Design::Hairline => {
            for (place, colour) in (0..).zip([wear.accent, wear.warning, wear.off]) {
                let stroke = part(0.06 + 0.3 * place as f32, 0.06, 0.27, 0.0);

                on.fill(
                    Rect {
                        height: thin,
                        ..stroke
                    },
                    colour,
                    thin / 2.0,
                );
            }
        }

        Design::Beside => {
            on.fill(part(0.0, 0.0, 1.0, 0.24), chrome, radius);
            blob(part(0.05, 0.06, 0.28, 0.13), wear.accent, on);
            blob(part(0.38, 0.06, 0.22, 0.13), wear.off, on);
        }

        Design::Ledger => {
            on.fill(part(0.0, 0.82, 1.0, 0.18), chrome, 0.0);
            on.fill(part(0.0, 0.82, 0.3, 0.18), wear.accent, 0.0);
        }

        Design::Island => {
            let island = part(0.26, 0.07, 0.48, 0.18);
            let pip = part(0.3, 0.1, 0.2, 0.12);

            on.fill(island, chrome, island.height / 2.0);
            on.fill(pip, wear.accent, pip.height / 2.0);
        }
    }

    on.border(
        at,
        edge,
        radius,
        if is_chosen { on.of(2.0) } else { on.thin() }.max(1.0),
    );

    if style.design == Design::Hairline {
        on.border(at, edge, radius, on.thin());
    }
}

fn draw_choice(key: &str, name: &str, within: Rect, behind: Rgb, on: &mut Sketch<'_>) {
    match key {
        "font.hinting" if name == "Desktop" => {
            on.icon_within(within, 34.0, Icon::Window, on.wear.text, behind);
        }

        "font.hinting" => draw_stems(name, within, on),
        "cursor.shape" => draw_cursor(name, within, behind, on),
        "cursor.motion" => draw_way(name, within, on),
        "font.ligatures" => draw_signs(name == "Joined", within, behind, on),
        _ => {}
    }
}

fn draw_stems(name: &str, within: Rect, on: &mut Sketch<'_>) {
    type Stem = (f32, f32, f32, f32, f32);

    let faint: [Stem; 4] = [
        (8.0, 2.0, STEM, 32.0, 0.45),
        (12.0, 2.0, STEM, 32.0, 0.75),
        (28.0, 2.0, STEM, 32.0, 0.75),
        (32.0, 2.0, STEM, 32.0, 0.45),
    ];
    let stems: Vec<Stem> = match name {
        "None" => faint
            .into_iter()
            .chain([
                (16.0, 14.0, 12.0, STEM, 0.45),
                (16.0, 18.0, 12.0, STEM, 0.75),
            ])
            .collect(),
        "Slight" => faint
            .into_iter()
            .chain([(16.0, 16.0, 12.0, STEM, 1.0)])
            .collect(),
        "Full" => vec![
            (10.0, 2.0, STEM, 32.0, 1.0),
            (30.0, 2.0, STEM, 32.0, 1.0),
            (14.0, 16.0, 16.0, STEM, 1.0),
        ],
        _ => vec![
            (8.0, 2.0, 6.0, 32.0, 1.0),
            (30.0, 2.0, 6.0, 32.0, 1.0),
            (14.0, 15.0, 16.0, 6.0, 1.0),
        ],
    };
    let at = within.centered(on.of(44.0), on.of(36.0));

    for (x, y, width, height, opacity) in stems {
        on.faded(
            Rect::new(
                at.x + on.of(x),
                at.y + on.of(y),
                on.of(width),
                on.of(height),
            ),
            on.wear.text,
            opacity,
            0.0,
        );
    }
}

fn draw_cursor(name: &str, within: Rect, behind: Rgb, on: &mut Sketch<'_>) {
    let letters = on.measure.sample;
    let at = within.centered(letters.width * 3.0, letters.height);

    let left = at.x + letters.width * 2.0;
    let thin = on.of(3.0);

    let cursor = match name {
        "Block" => Rect::new(left, at.y, letters.width, letters.height),
        "Beam" => Rect::new(left, at.y, thin, letters.height),
        _ => Rect::new(left, at.bottom() - thin, letters.width, thin),
    };

    on.write(
        at.x,
        at.y,
        "ab",
        Ink::of(on.wear.text, behind).sized(Size::Sample),
    );
    on.fill(cursor, on.wear.accent, 0.0);
}

fn draw_way(name: &str, within: Rect, on: &mut Sketch<'_>) {
    let ghosts: &[(f32, f32, f32)] = match name {
        "None" => &[(4.0, 10.0, 0.28), (64.0, 10.0, 1.0)],
        "Glide" => &[
            (4.0, 10.0, 0.18),
            (19.0, 10.0, 0.28),
            (34.0, 10.0, 0.42),
            (49.0, 10.0, 0.62),
            (64.0, 10.0, 1.0),
        ],
        _ => &[
            (4.0, 15.0, 0.12),
            (19.0, 15.0, 0.25),
            (34.0, 15.0, 0.42),
            (49.0, 15.0, 0.64),
            (64.0, 10.0, 1.0),
        ],
    };
    let at = within.centered(on.of(78.0), on.of(20.0));

    for (x, width, opacity) in ghosts {
        on.faded(
            Rect::new(at.x + on.of(*x), at.y, on.of(*width), at.height),
            on.wear.accent,
            *opacity,
            0.0,
        );
    }
}

fn draw_signs(is_joined: bool, within: Rect, behind: Rgb, on: &mut Sketch<'_>) {
    let ink = Ink::of(on.wear.text, behind).sized(Size::Sample);

    if !is_joined {
        on.middle(within, "-> !=", ink);
        return;
    }

    let width = on.measure.sample.width;
    let at = within.centered(width * 5.0, within.height);

    for (left, icon) in [(at.x, Icon::Arrow), (at.x + width * 3.0, Icon::NotEqual)] {
        on.icon_within(
            Rect::new(left, at.y, width * 2.0, at.height),
            22.0,
            icon,
            on.wear.text,
            behind,
        );
    }
}

pub fn draw_spacing(key: &str, value: f64, within: Rect, on: &mut Sketch<'_>) {
    let gap = on.of((6.0 + value as f32).clamp(0.0, 24.0));

    for place in 0..3 {
        let place = place as f32;

        let bar = if key == "font.letter-spacing" {
            let (wide, tall) = (on.of(14.0), on.of(24.0));

            Rect::new(
                within.x + (wide + gap) * place,
                within.y + ((within.height - tall) / 2.0).round(),
                wide,
                tall,
            )
        } else {
            let tall = on.of(5.0);
            let gap = gap.min(on.of(14.0));

            let whole = 3.0 * tall + 2.0 * gap;

            Rect::new(
                within.x,
                (within.y + (within.height - whole) / 2.0).round() + (tall + gap) * place,
                on.of(120.0).min(within.width),
                tall,
            )
        };

        on.fill(bar, on.wear.faint, on.of(3.0).min(bar.height / 2.0));
    }
}

pub fn draw_opacity(opacity: f32, within: Rect, inset: Rgb, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let radius = on.of(9.0);
    let stripe = on.of(12.0);

    let outer = on.clip_within(within);

    on.fill(within, inset, radius);

    let count = (within.width / (2.0 * stripe)) as usize + 1;

    for place in 0..count {
        let left = within.x + 2.0 * stripe * place as f32;

        on.fill(
            Rect::new(
                left,
                within.y,
                stripe.min((within.right() - left).max(0.0)),
                within.height,
            ),
            wear.off,
            0.0,
        );
    }

    let aside = (within.width * 0.22).round();
    let window = Rect {
        x: within.x + aside,
        y: within.y + on.of(9.0),
        width: within.width - 2.0 * aside,
        height: within.height - on.of(18.0),
    };

    on.faded(window, wear.ground, opacity, on.of(7.0));
    on.border(window, wear.line, on.of(7.0), on.thin());
    on.clip_to(outer);
}

pub fn draw_day_and_night(within: Rect, told: &Told<'_>, on: &mut Sketch<'_>) {
    let theme = &told.config.theme;
    let halves: Vec<(&str, &str)> = if theme.follows_the_desktop() {
        vec![
            ("By day", theme.named(false)),
            ("By night", theme.named(true)),
        ]
    } else {
        vec![("Always", theme.named(told.is_dark))]
    };
    let each = (within.width / halves.len() as f32).round();
    let radius = on.of(9.0);
    let line = on.measure.small.height + on.of(2.0);

    for (place, (when, name)) in (0..).zip(halves) {
        let Some((_, worn)) = told.themes.iter().find(|(known, _)| known == name) else {
            continue;
        };
        let half = Rect {
            x: within.x + each * place as f32,
            width: each,
            ..within
        };
        let top = (half.y + (half.height - 2.0 * line) / 2.0).round();
        let ink = Ink::of(worn.foreground, worn.background).small();

        on.fill(half, worn.background, radius);
        on.border(half, on.wear.line, radius, on.thin());

        for (y, text) in [(top, when), (top + line, name)] {
            on.middle(
                Rect {
                    y,
                    height: line,
                    ..half
                },
                text,
                ink,
            );
        }
    }
}

pub const fn icon_of(section: Section) -> Icon {
    match section {
        Section::Appearance => Icon::Look,
        Section::Font => Icon::Font,
        Section::Cursor => Icon::Cursor,
        Section::Window => Icon::Window,
        Section::Terminal => Icon::Terminal,
        Section::Keys => Icon::Keys,
    }
}
