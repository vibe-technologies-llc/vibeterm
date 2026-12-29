use std::{collections::HashMap, fmt, sync::Arc};

use parking_lot::Mutex;
use swash::shape::ShapeContext;
use unicode_width::UnicodeWidthChar;

use crate::{Lettering, Manner, Typeface, typesetter::measured};

const MOST_KEPT: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sign {
    Ours(u16),
    Elsewhere { letter: char, cells: usize },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub sign: Sign,
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub signs: Vec<Placed>,
    pub width: f32,
}

#[derive(Default)]
struct Kept {
    shaping: ShapeContext,
    lines: HashMap<(u32, Manner), HashMap<Box<str>, Arc<Line>>>,
    count: usize,
}

pub struct Prose {
    typeface: Typeface,
    kept: Mutex<Kept>,
}

impl fmt::Debug for Prose {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Prose")
            .field("typeface", &self.typeface)
            .finish_non_exhaustive()
    }
}

impl Prose {
    pub fn new(typeface: Typeface) -> Self {
        Self {
            typeface,
            kept: Mutex::default(),
        }
    }

    pub fn typeface(&self) -> &Typeface {
        &self.typeface
    }

    pub fn line(&self, text: &str, pixels: f32, manner: Manner) -> Arc<Line> {
        let mut kept = self.kept.lock();
        let voice = (pixels.to_bits(), manner);

        if let Some(line) = kept.lines.get(&voice).and_then(|lines| lines.get(text)) {
            return Arc::clone(line);
        }

        if kept.count >= MOST_KEPT {
            kept.lines.clear();
            kept.count = 0;
        }

        let line = Arc::new(self.set(text, pixels, manner, &mut kept.shaping));

        kept.count += 1;
        kept.lines
            .entry(voice)
            .or_default()
            .insert(Box::from(text), Arc::clone(&line));
        line
    }

    fn set(&self, text: &str, pixels: f32, manner: Manner, shaping: &mut ShapeContext) -> Line {
        let face = self.typeface.face(manner);
        let mut line = Line::default();
        let mut left = text;

        while let Some(letter) = left.chars().next() {
            if !face.has(letter) {
                let cells = letter.width().unwrap_or(0);

                if cells > 0 {
                    let plain = self.typeface.face(Manner::Plain);
                    let cell = measured(plain, Lettering::of(pixels)).cell;

                    line.signs.push(Placed {
                        sign: Sign::Elsewhere { letter, cells },
                        x: line.width.round(),
                        y: 0.0,
                    });
                    line.width = line.width.round() + (cells as u32 * cell.width.get()) as f32;
                }

                left = &left[letter.len_utf8()..];
                continue;
            }

            let end = left
                .char_indices()
                .find(|(_, letter)| !face.has(*letter))
                .map_or(left.len(), |(place, _)| place);
            let mut shaper = shaping
                .builder(face.font())
                .size(pixels)
                .variations(face.variations())
                .features([("calt", 0)])
                .build();

            shaper.add_str(&left[..end]);
            shaper.shape_with(|shaped| {
                for glyph in shaped.glyphs {
                    line.signs.push(Placed {
                        sign: Sign::Ours(glyph.id),
                        x: line.width + glyph.x,
                        y: glyph.y,
                    });
                    line.width += glyph.advance;
                }
            });
            left = &left[end..];
        }

        line
    }
}

#[cfg(test)]
mod tests {
    use super::{Prose, Sign};
    use crate::{Fonts, Manner};

    fn prose() -> Option<Prose> {
        Fonts::installed().interface().map(Prose::new)
    }

    #[test]
    fn a_line_is_as_wide_as_its_letters_and_not_as_many_cells() {
        let Some(prose) = prose() else {
            return;
        };
        let width = |text: &str| prose.line(text, 13.0, Manner::Plain).width;

        assert!(width("iiii") < width("mmmm"));
        assert!(width("Set") < width("Settings"));
        assert_eq!(width(""), 0.0);
        assert!((width("aaaa") - 2.0 * width("aa")).abs() < 0.1);
    }

    #[test]
    fn signs_are_drawn_as_they_are_written() {
        let Some(prose) = prose() else {
            return;
        };
        let apart = |text: &str| prose.line(text, 13.0, Manner::Plain).signs[0].sign;
        let together = prose.line("->", 13.0, Manner::Plain);
        let signs: Vec<Sign> = together.signs.iter().map(|placed| placed.sign).collect();

        assert_eq!(signs, [apart("-"), apart(">")]);
    }

    #[test]
    fn a_letter_the_font_lacks_keeps_its_place_in_the_line() {
        const LACKED: char = '\u{e0a0}';

        let Some(prose) = prose() else {
            return;
        };

        if prose.typeface().face(Manner::Plain).has(LACKED) {
            return;
        }

        let line = prose.line("a\u{e0a0}b", 13.0, Manner::Plain);
        let [first, lacked, last] = line.signs[..] else {
            panic!("{line:?}");
        };

        assert!(matches!(
            lacked.sign,
            Sign::Elsewhere { letter: LACKED, .. }
        ));
        assert!(first.x < lacked.x && lacked.x < last.x && last.x < line.width);
    }
}
