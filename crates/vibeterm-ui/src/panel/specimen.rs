use vibeterm_config::CursorShape;
use vibeterm_core::Rgb;
use vibeterm_theme::Theme;

use super::Told;
use crate::{Ink, Lettered, Moving, Rect, Shape, Size, Sketch, Tint, Word};

const FOREGROUND: usize = 16;
const FAINT: usize = 8;
const WRITTEN_BOLD: [&str; 2] = ["main", "error"];
const LINES: [&[(&str, usize)]; 4] = [
    &[
        ("~/vibeterm", 2),
        (" > cargo test ", FOREGROUND),
        ("--release", 6),
    ],
    &[
        ("fn", 5),
        (" ", FOREGROUND),
        ("main", 4),
        ("() -> Result<(), Error> { ", FOREGROUND),
        ("// il1I| O0", FAINT),
    ],
    &[
        ("    ", FOREGROUND),
        ("if", 5),
        (" x != y && a >= b { ", FOREGROUND),
        ("\"done\"", 2),
        (" }", FOREGROUND),
    ],
    &[
        ("error", 1),
        (": expected ", FOREGROUND),
        ("`;`", 3),
        (" at ", FOREGROUND),
        ("src/main.rs:12:5", 4),
    ],
];
const STOPS: [f32; 5] = [4.0, 12.0, 30.0, 8.0, 21.0];
const LINES_BY_THE_CURSOR: usize = 3;

pub fn draw_specimen_in(within: Rect, lettered: Lettered, told: &Told<'_>, on: &mut Sketch<'_>) {
    let theme = told.theme;
    let mut words = Vec::new();

    for (row, line) in LINES.iter().enumerate() {
        let mut column = 0;

        for (text, colour) in *line {
            words.push(Word {
                row,
                column,
                text: (*text).to_owned(),
                colour: colour_of(*colour, theme),
                is_bold: WRITTEN_BOLD.contains(text),
            });
            column += text.chars().count();
        }
    }

    on.shapes.push(Shape::Specimen {
        rect: within,
        words,
        lettered,
        behind: theme.background,
        opacity: 1.0,
    });
}

pub fn draw_the_cursor(within: Rect, told: &Told<'_>, on: &mut Sketch<'_>) {
    let theme = told.theme;
    let cursor = &told.config.cursor;
    let letters = on.measure.terminal;
    let whole = letters.height * LINES_BY_THE_CURSOR as f32;
    let top = (within.y + ((within.height - whole) / 2.0).max(0.0)).round();
    let across = (within.width / letters.width) as usize;

    let line = top + letters.height;
    let stops: Vec<Rect> = STOPS
        .iter()
        .map(|column| {
            let left = within.x + letters.width * column;
            let thin = on.of(2.0).max(1.0);

            match cursor.shape {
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
        motion: cursor.motion,
        speed: cursor.speed,
    });

    for (row, words) in (0..).zip(LINES).take(LINES_BY_THE_CURSOR) {
        let mut column = 0;

        for (word, colour) in words {
            let left = across.saturating_sub(column);
            let shown: String = word.chars().take(left).collect();

            on.write(
                within.x + letters.width * column as f32,
                top + letters.height * row as f32,
                &shown,
                Ink::of(colour_of(*colour, theme), theme.background).sized(Size::Terminal),
            );
            column += word.chars().count();
        }
    }
}

fn colour_of(place: usize, theme: &Theme) -> Rgb {
    match place {
        FOREGROUND => theme.foreground,
        FAINT => theme.bright[0],
        place => theme.normal[place],
    }
}
