use std::{num::NonZeroU32, sync::Arc};

use swash::{
    GlyphId,
    scale::{Render, ScaleContext, Source, StrikeWith, image::Content},
    zeno::{Angle, Placement, Transform, Vector},
};
use vibeterm_core::CellSize;

use crate::{
    Face, Manner, Typeface,
    drawn::{drawn, draws},
    fitted::{Fitters, Hinting, is_within_reach},
    fonts::is_ignorable,
    shaping::Shaper,
    srgb,
};

pub(crate) const WIDTH_IS_THAT_OF: char = '0';
const SLANT: f32 = 14.0;
const THICKENED_BY: f32 = 1.0 / 28.0;
const MAY_OVERHANG: f32 = 1.12;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lettering {
    pub pixels: f32,
    pub hinting: Hinting,
    pub letter_spacing: i32,
    pub line_spacing: i32,
}

pub fn pixels_of(points: f32, scale: f32) -> f32 {
    const PIXELS_A_POINT: f32 = 96.0 / 72.0;

    points * PIXELS_A_POINT * scale
}

impl Lettering {
    pub fn of(pixels: f32) -> Self {
        Self {
            pixels,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    pub cell: CellSize,
    pub aside: i32,
    pub baseline: u32,
    pub capital: u32,
    pub underline: u32,
    pub strike: u32,
    pub line: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Coverage,
    LinearPremultipliedSrgb,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glyph {
    pub ink: Ink,
    pub left: i32,
    pub top: i32,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Set {
    Glyph(Glyph),
    Blank,
    NotInTheFont,
}

struct Piece {
    glyph: GlyphId,
    x: f32,
    y: f32,
}

pub struct Typesetter {
    typeface: Typeface,
    lettering: Lettering,
    metrics: Metrics,
    fitters: Fitters,
    scaling: ScaleContext,
    shaping: Shaper,
}

impl Typesetter {
    pub fn new(typeface: Typeface, lettering: Lettering) -> Self {
        Self {
            metrics: measured(typeface.face(Manner::Plain), lettering),
            typeface,
            lettering,
            fitters: Fitters::default(),
            scaling: ScaleContext::new(),
            shaping: Shaper::default(),
        }
    }

    pub fn metrics(&self) -> Metrics {
        self.metrics
    }

    pub fn typeface(&self) -> &Typeface {
        &self.typeface
    }

    pub fn family(&self) -> &str {
        &self.typeface.family
    }

    pub fn resize(&mut self, pixels: f32) {
        self.lettering.pixels = pixels;
        self.metrics = measured(self.typeface.face(Manner::Plain), self.lettering);
        self.fitters.clear();
    }

    pub fn set(&mut self, cluster: &str, manner: Manner, cells: u32) -> Set {
        let mut letters = cluster.chars();

        let (Some(first), rest) = (letters.next(), letters.as_str()) else {
            return Set::Blank;
        };

        if rest.is_empty() {
            if first.is_whitespace() || first.is_control() {
                return Set::Blank;
            }

            if draws(first) {
                return drawn(first, self.metrics).map_or(Set::Blank, Set::Glyph);
            }
        }

        let face = Arc::clone(self.typeface.face(manner));
        let wants_colour = rest.contains('\u{fe0f}');

        if !face.has(first) || wants_colour && !face.is_coloured() {
            return Set::NotInTheFont;
        }

        let must_cover = rest.chars().any(|letter| !is_ignorable(letter));

        self.set_in_face(&face, cluster, cells, must_cover)
    }

    pub fn set_a_symbol(&mut self, face: &Arc<Face>, symbol: char, may_spill: bool) -> Set {
        const SPILLS_OVER: f32 = 1.8;

        let glyph = face.font().charmap().map(symbol);
        let width = self.metrics.cell.width.get() as f32;
        let height = self.metrics.cell.height.get();
        let room = if may_spill {
            width * SPILLS_OVER
        } else {
            width
        };

        let Some(whole) = self.rendered(face, glyph, self.lettering.pixels) else {
            return Set::Blank;
        };

        let is_too_large = whole.width as f32 > room || whole.height > height;
        let share = (room / whole.width as f32).min(height as f32 / whole.height as f32);
        let middle = whole.top as f32 + whole.height as f32 / 2.0;

        let fitted = if is_too_large {
            self.rendered(face, glyph, self.lettering.pixels * share)
        } else {
            Some(whole)
        };

        let Some(mut fitted) = fitted else {
            return Set::Blank;
        };

        fitted.left = ((width - fitted.width as f32) / 2.0).max(0.0).round() as i32;
        fitted.top = (middle - fitted.height as f32 / 2.0).round() as i32;

        Set::Glyph(fitted)
    }

    pub fn set_in(&mut self, face: &Arc<Face>, cluster: &str, cells: u32) -> Set {
        self.set_in_face(face, cluster, cells, false)
    }

    fn set_in_face(
        &mut self,
        face: &Arc<Face>,
        cluster: &str,
        cells: u32,
        must_cover: bool,
    ) -> Set {
        let room = (self.metrics.cell.width.get() * cells) as f32;
        let height = self.metrics.cell.height.get() as f32;
        let mut pixels = self.lettering.pixels;

        let (mut pieces, mut advance, is_missing) = self.shaped(face, cluster, pixels);

        if must_cover && is_missing {
            return Set::NotInTheFont;
        }

        let most = if face.is_coloured() {
            room.min(height * advance / pixels.max(1.0))
        } else {
            room * MAY_OVERHANG
        };

        if advance > most && advance > 0.0 {
            pixels *= most / advance;
            (pieces, advance, _) = self.shaped(face, cluster, pixels);
        }

        let is_ours = self.typeface.has(face);
        let inset = if is_ours {
            self.metrics.aside as f32
        } else {
            ((room - advance) / 2.0).max(0.0).floor()
        };

        let mut whole: Option<Glyph> = None;

        for piece in pieces {
            let Some(glyph) = self.rendered(face, piece.glyph, pixels) else {
                continue;
            };

            let placed = Glyph {
                left: glyph.left + (inset + piece.x).round() as i32,
                top: glyph.top - piece.y.round() as i32,
                ..glyph
            };

            whole = Some(match whole {
                Some(whole) => laid_over(&whole, &placed),
                None => placed,
            });
        }

        match whole {
            Some(mut glyph) if glyph.ink == Ink::LinearPremultipliedSrgb => {
                let over = height - glyph.height as f32;

                glyph.top = (over / 2.0).floor() as i32;
                Set::Glyph(glyph)
            }

            Some(glyph) => Set::Glyph(glyph),
            None => Set::Blank,
        }
    }

    pub fn set_sign(&mut self, glyph: u16, manner: Manner, aside: f32) -> Option<Glyph> {
        let face = Arc::clone(self.typeface.face(manner));

        self.rendered_aside(&face, glyph, self.lettering.pixels, aside)
    }

    pub fn set_joined(&mut self, run: &str, manner: Manner) -> Option<Vec<(u16, Glyph)>> {
        let face = Arc::clone(self.typeface.face(manner));
        let map = face.font().charmap();
        let pixels = self.lettering.pixels;
        let aside = self.metrics.aside;

        let mut pieces = Vec::new();
        let mut is_joined = false;
        let shaped = self
            .shaping
            .shaped(&face, run, pixels, &self.typeface.features);

        for sign in &shaped {
            let letter = run.get(sign.from..).and_then(|rest| rest.chars().next());

            is_joined |= letter.is_none_or(|letter| map.map(letter) != sign.glyph);
            pieces.push((sign.from as u16, sign.glyph, sign.x, sign.y));
        }

        is_joined |= shaped.len() != run.chars().count();

        if !is_joined || pieces.iter().any(|(_, glyph, ..)| *glyph == 0) {
            return None;
        }

        Some(
            pieces
                .into_iter()
                .filter_map(|(column, glyph, x, y)| {
                    let glyph = self.rendered(&face, glyph, pixels)?;

                    Some((
                        column,
                        Glyph {
                            left: glyph.left + aside + x.round() as i32,
                            top: glyph.top - y.round() as i32,
                            ..glyph
                        },
                    ))
                })
                .collect(),
        )
    }

    fn shaped(&mut self, face: &Face, cluster: &str, pixels: f32) -> (Vec<Piece>, f32, bool) {
        let font = face.font();
        let mut letters = cluster.chars();

        if let (Some(letter), None) = (letters.next(), letters.next())
            && self.typeface.features.is_empty()
        {
            let glyph = font.charmap().map(letter);
            let coords: Vec<_> = font
                .variations()
                .normalized_coords(face.variations())
                .collect();

            let advance = font
                .glyph_metrics(&coords)
                .scale(pixels)
                .advance_width(glyph);

            return (
                vec![Piece {
                    glyph,
                    x: 0.0,
                    y: 0.0,
                }],
                advance,
                glyph == 0,
            );
        }

        let mut pieces = Vec::new();
        let mut advance = 0.0;
        let mut is_missing = false;

        for sign in self
            .shaping
            .shaped(face, cluster, pixels, &self.typeface.features)
        {
            if sign.glyph != 0 {
                pieces.push(Piece {
                    glyph: sign.glyph,
                    x: advance + sign.x,
                    y: sign.y,
                });
                advance += sign.advance;
            } else {
                is_missing = true;
            }
        }

        (pieces, advance, is_missing)
    }

    fn rendered(&mut self, face: &Arc<Face>, glyph: GlyphId, pixels: f32) -> Option<Glyph> {
        self.rendered_aside(face, glyph, pixels, 0.0)
    }

    fn rendered_aside(
        &mut self,
        face: &Arc<Face>,
        glyph: GlyphId,
        pixels: f32,
        aside: f32,
    ) -> Option<Glyph> {
        let hinting = self.lettering.hinting;
        let is_fitted = hinting != Hinting::None
            && !(face.is_coloured() || face.is_thickened || face.is_slanted);

        if is_fitted
            && let Some((mask, placement)) = self.fitters.drawn(face, glyph, pixels, aside, hinting)
        {
            return self.placed(Ink::Coverage, placement, mask);
        }

        let mut scaler = self
            .scaling
            .builder(face.font())
            .size(pixels)
            .hint(hinting != Hinting::None)
            .variations(face.variations())
            .build();

        let is_too_large = [
            scaler.scale_outline(glyph),
            scaler.scale_color_outline(glyph),
        ]
        .iter()
        .flatten()
        .any(|outline| {
            outline
                .points()
                .iter()
                .any(|at| !is_within_reach(*at, pixels))
        });

        if is_too_large || !face.claims_no_picture_too_large_to_decode(glyph) {
            return None;
        }

        let mut render = Render::new(&[
            Source::ColorOutline(0),
            Source::ColorBitmap(StrikeWith::BestFit),
            Source::Outline,
        ]);

        render.offset(Vector::new(aside, 0.0));

        if face.is_thickened {
            render.embolden(pixels * THICKENED_BY);
        }

        if face.is_slanted {
            render.transform(Some(Transform::skew(
                Angle::from_degrees(SLANT),
                Angle::ZERO,
            )));
        }

        let mut image = render.render(&mut scaler, glyph)?;

        let ink = match image.content {
            Content::Color => {
                match image.source {
                    Source::ColorOutline(_) => {
                        srgb::premultiply_from_srgb_premultiplied(&mut image.data);
                    }

                    Source::ColorBitmap(_) | Source::Bitmap(_) | Source::Outline => {
                        srgb::premultiply_straight(&mut image.data);
                    }
                }

                Ink::LinearPremultipliedSrgb
            }

            Content::Mask | Content::SubpixelMask => Ink::Coverage,
        };

        self.placed(ink, image.placement, image.data)
    }

    fn placed(&self, ink: Ink, placement: Placement, pixels: Vec<u8>) -> Option<Glyph> {
        if placement.width == 0 || placement.height == 0 {
            return None;
        }

        Some(Glyph {
            ink,
            left: placement.left,
            top: self.metrics.baseline as i32 - placement.top,
            width: placement.width,
            height: placement.height,
            pixels,
        })
    }
}

pub(crate) fn measured(face: &Face, lettering: Lettering) -> Metrics {
    let Lettering {
        pixels,
        letter_spacing,
        line_spacing,
        ..
    } = lettering;
    let font = face.font();
    let coords: Vec<_> = font
        .variations()
        .normalized_coords(face.variations())
        .collect();

    let lines = font.metrics(&coords).scale(pixels);
    let letter = font.charmap().map(WIDTH_IS_THAT_OF);
    let width = font
        .glyph_metrics(&coords)
        .scale(pixels)
        .advance_width(letter);

    let above = lines.ascent.ceil() + (lines.leading / 2.0).round();
    let whole = above + lines.descent.ceil() + (lines.leading / 2.0).round();

    let height = whole_pixels(whole + line_spacing as f32);
    let baseline = above + (line_spacing as f32 / 2.0).floor();

    let baseline = (baseline as u32).min(height.get());
    let line = whole_pixels(lines.stroke_size.round()).min(height).get();
    let below = whole_pixels(-lines.underline_offset.round()).get();
    let capital = face.capital_at(pixels).unwrap_or(lines.cap_height);
    let struck = if lines.strikeout_offset > 0.0 {
        lines.strikeout_offset
    } else {
        capital / 3.0
    };

    Metrics {
        cell: CellSize {
            width: whole_pixels(width.round() + letter_spacing as f32),
            height,
        },
        aside: letter_spacing.div_euclid(2),
        baseline,
        capital: (capital.round() as u32).clamp(1, baseline.max(1)),
        underline: baseline.saturating_add(below).min(height.get() - line),
        strike: baseline.saturating_sub(struck.round() as u32),
        line,
    }
}

fn whole_pixels(length: f32) -> NonZeroU32 {
    NonZeroU32::new(length as u32).unwrap_or(NonZeroU32::MIN)
}

fn laid_over(under: &Glyph, over: &Glyph) -> Glyph {
    if under.ink != over.ink {
        return if under.ink == Ink::LinearPremultipliedSrgb {
            under.clone()
        } else {
            over.clone()
        };
    }

    let bytes = if under.ink == Ink::LinearPremultipliedSrgb {
        4
    } else {
        1
    };
    let left = under.left.min(over.left);
    let top = under.top.min(over.top);
    let right = (under.left + under.width as i32).max(over.left + over.width as i32);
    let bottom = (under.top + under.height as i32).max(over.top + over.height as i32);

    let width = (right - left) as u32;
    let height = (bottom - top) as u32;

    let mut pixels = vec![0; (width * height) as usize * bytes];

    for glyph in [under, over] {
        let across = (glyph.left - left) as usize;
        let down = (glyph.top - top) as usize;

        for (row, line) in glyph
            .pixels
            .chunks_exact(glyph.width as usize * bytes)
            .enumerate()
        {
            let start = ((down + row) * width as usize + across) * bytes;
            let into = &mut pixels[start..start + line.len()];

            if under.ink == Ink::LinearPremultipliedSrgb {
                for (place, pixel) in into
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(line.as_chunks::<4>().0)
                {
                    srgb::lay_over_linear_premultiplied(place, *pixel);
                }
            } else {
                for (place, pixel) in into.iter_mut().zip(line) {
                    *place = (*place).max(*pixel);
                }
            }
        }
    }

    Glyph {
        ink: under.ink,
        left,
        top,
        width,
        height,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use std::{env, sync::mpsc::channel, thread, time::Duration};

    use super::{Glyph, Ink, Lettering, Set, Typesetter};
    use crate::{Error, Face, Fonts, Hinting, Manner, Prose, Typeface, fonts::Installed};

    fn typesetter(fonts: &Fonts, pixels: f32) -> Option<Typesetter> {
        lettered(fonts, Lettering::of(pixels))
    }

    fn lettered(fonts: &Fonts, lettering: Lettering) -> Option<Typesetter> {
        let is_required = env::var_os("VIBETERM_FONT_TESTS").is_some_and(|said| said == "required");

        match fonts.monospace() {
            Err(Error::NoMonospace) if !is_required => None,
            found => Some(Typesetter::new(found.unwrap(), lettering)),
        }
    }

    #[test]
    fn a_cell_grows_with_the_font_and_is_taller_than_wide() {
        let fonts = Fonts::installed();
        let Some(mut typesetter) = typesetter(&fonts, 16.0) else {
            return;
        };
        let small = typesetter.metrics();

        typesetter.resize(32.0);

        let large = typesetter.metrics();

        assert!(small.cell.height > small.cell.width);
        assert!(large.cell.height > small.cell.height);
        assert!(large.cell.width > small.cell.width);
        assert!(small.underline > small.baseline);
        assert!(small.underline + small.line <= small.cell.height.get());
        assert!(small.strike < small.baseline);
    }

    fn sharpness(glyph: &Glyph) -> f32 {
        let solid = glyph.pixels.iter().filter(|pixel| **pixel > 250).count();
        let inked = glyph.pixels.iter().filter(|pixel| **pixel > 0).count();

        solid as f32 / inked as f32
    }

    #[test]
    fn a_letter_fitted_to_the_pixels_has_more_solid_ones() {
        let fonts = Fonts::installed();
        let sharpness_with = |hinting, pixels| {
            let mut typesetter = lettered(
                &fonts,
                Lettering {
                    hinting,
                    ..Lettering::of(pixels)
                },
            )?;
            let letters = "lithnmuHILTEF";

            let total: f32 = letters
                .chars()
                .map(|letter| {
                    let set = typesetter.set(letter.encode_utf8(&mut [0; 4]), Manner::Plain, 1);

                    match set {
                        Set::Glyph(glyph) => sharpness(&glyph),
                        _ => panic!("no {letter}"),
                    }
                })
                .sum();

            Some(total / letters.len() as f32)
        };

        for pixels in [15.0, 17.3, 18.7] {
            let Some(none) = sharpness_with(Hinting::None, pixels) else {
                return;
            };
            let strong = sharpness_with(Hinting::Strong, pixels).unwrap();

            assert!(strong > none, "{pixels}: {none} and {strong}");
        }
    }

    #[test]
    fn spacing_widens_a_cell_and_keeps_its_letter_in_the_middle() {
        let fonts = Fonts::installed();
        let Some(mut plain) = typesetter(&fonts, 16.0) else {
            return;
        };
        let spaced = Lettering {
            letter_spacing: 2,
            line_spacing: 4,
            ..Lettering::of(16.0)
        };

        let mut spaced = lettered(&fonts, spaced).unwrap();

        let was = plain.metrics();
        let is = spaced.metrics();

        assert_eq!(is.cell.width.get(), was.cell.width.get() + 2);
        assert_eq!(is.cell.height.get(), was.cell.height.get() + 4);
        assert_eq!(is.baseline, was.baseline + 2);

        let (Set::Glyph(was), Set::Glyph(is)) = (
            plain.set("n", Manner::Plain, 1),
            spaced.set("n", Manner::Plain, 1),
        ) else {
            panic!("no n");
        };

        assert_eq!((is.left, is.top), (was.left + 1, was.top + 2));
        assert_eq!(is.pixels, was.pixels);
    }

    #[test]
    fn a_feature_asked_for_changes_a_letter_set_alone() {
        let fonts = Fonts::installed();
        let changed = fonts.monospace_families().into_iter().any(|family| {
            let typeface = fonts.family(family).unwrap();
            let mut plain = Typesetter::new(typeface.clone(), Lettering::of(32.0));

            [*b"zero", *b"ss01", *b"cv01"].into_iter().any(|feature| {
                let mut asked = Typesetter::new(
                    typeface.clone().with_features(&[(feature, 1)]),
                    Lettering::of(32.0),
                );

                ["0", "a", "g"].into_iter().any(|letter| {
                    plain.set(letter, Manner::Plain, 1) != asked.set(letter, Manner::Plain, 1)
                })
            })
        });

        assert!(
            changed || env::var_os("VIBETERM_FONT_TESTS").is_none_or(|said| said != "required")
        );
    }

    #[test]
    fn a_letter_is_set_within_its_cell_and_a_space_is_blank() {
        let fonts = Fonts::installed();
        let Some(mut typesetter) = typesetter(&fonts, 20.0) else {
            return;
        };
        let cell = typesetter.metrics().cell;

        for manner in Manner::ALL {
            let Set::Glyph(glyph) = typesetter.set("M", manner, 1) else {
                panic!("no M in {manner:?}");
            };

            assert_eq!(glyph.ink, Ink::Coverage);
            assert_eq!(glyph.pixels.len(), (glyph.width * glyph.height) as usize);
            assert!(glyph.top >= 0);
            assert!(glyph.top + glyph.height as i32 <= cell.height.get() as i32);
        }

        assert_eq!(typesetter.set(" ", Manner::Plain, 1), Set::Blank);
        assert_eq!(typesetter.set("", Manner::Plain, 1), Set::Blank);
        assert_eq!(typesetter.set("🚀", Manner::Plain, 2), Set::NotInTheFont);
    }

    #[test]
    fn a_symbol_of_another_font_fits_its_cell_and_is_larger_where_it_may_spill() {
        let fonts = Fonts::installed();
        let Some(mut typesetter) = typesetter(&fonts, 32.0) else {
            return;
        };
        let width = typesetter.metrics().cell.width.get();
        let Some(face) = fonts.covering("⏺", Manner::Plain, false, &[]) else {
            return;
        };

        let Set::Glyph(kept_in) = typesetter.set_a_symbol(&face, '⏺', false) else {
            panic!("no symbol");
        };
        let Set::Glyph(spilling) = typesetter.set_a_symbol(&face, '⏺', true) else {
            panic!("no symbol");
        };

        assert!(kept_in.width <= width + 1);
        assert!(spilling.width >= kept_in.width);
        assert!(spilling.width <= 2 * width);
    }

    #[test]
    fn an_accent_joins_its_letter_and_an_emoji_fits_its_cells() {
        let fonts = Fonts::installed();
        let Some(mut typesetter) = typesetter(&fonts, 20.0) else {
            return;
        };
        let cell = typesetter.metrics().cell;

        let Set::Glyph(plain) = typesetter.set("e", Manner::Plain, 1) else {
            panic!("no e");
        };
        let Set::Glyph(accented) = typesetter.set("e\u{301}", Manner::Plain, 1) else {
            panic!("no accented e");
        };

        assert!(accented.top < plain.top);

        for emoji in ["🚀", "🇫🇷", "👩\u{200d}🚀"] {
            let Some(face) = fonts.covering(emoji, Manner::Plain, true, &[]) else {
                return;
            };
            let Set::Glyph(glyph) = typesetter.set_in(&face, emoji, 2) else {
                panic!("no {emoji}");
            };

            assert_eq!(glyph.ink, Ink::LinearPremultipliedSrgb);
            assert_eq!(
                glyph.pixels.len(),
                4 * (glyph.width * glyph.height) as usize
            );
            assert!(glyph.width <= 2 * cell.width.get() + 2, "{emoji}");
            assert!(glyph.height <= cell.height.get() + 2, "{emoji}");
        }
    }

    struct Chance(u64);

    impl Chance {
        fn below(&mut self, most: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 % most.max(1) as u64) as usize
        }
    }

    fn damaged(font: &[u8], chance: &mut Chance) -> Vec<u8> {
        const HEADER: usize = 12;
        const RECORD: usize = 16;
        const MOST_DAMAGED: usize = 40;
        const WHERE_TABLES_BEGIN: usize = 4000;

        let mut data = font.to_vec();
        let number = |at: usize| u32::from_be_bytes(font[at..at + 4].try_into().unwrap()) as usize;
        let tables = usize::from(u16::from_be_bytes([font[4], font[5]]));

        for _ in 0..=chance.below(MOST_DAMAGED) {
            let record = HEADER + chance.below(tables) * RECORD;
            let (start, length) = (number(record + 8), number(record + 12));
            let reach = if chance.below(2) == 0 {
                length.min(WHERE_TABLES_BEGIN)
            } else {
                length
            };

            if let Some(byte) = data.get_mut(start + chance.below(reach)) {
                *byte = [0, u8::MAX, chance.below(256) as u8][chance.below(3)];
            }
        }

        data
    }

    #[test]
    fn a_damaged_font_is_drawn_badly_and_never_forever() {
        const ROUNDS: usize = 400;
        const LONGEST: Duration = Duration::from_secs(20);

        let fonts = Fonts::installed();
        let Ok(typeface) = fonts.monospace() else {
            return;
        };
        let font = typeface.face(Manner::Plain).data().to_vec();

        if !matches!(font[..4], [0, 1, 0, 0] | [b'O', b'T', b'T', b'O']) {
            return;
        }

        let installed = Installed {
            path: "damaged".into(),
            index: 0,
            families: Vec::new(),
            weight: 400,
            is_slanted: false,
            is_monospaced: true,
        };
        let (done, over) = channel();

        thread::spawn(move || {
            let mut chance = Chance(0x9e37_79b9_7f4a_7c15);

            for round in 0..ROUNDS {
                let manner = Manner::ALL[round % Manner::ALL.len()];
                let data = damaged(&font, &mut chance);

                let Some(face) = Face::of((data, installed.index), &installed, manner, 700) else {
                    done.send(()).unwrap();
                    continue;
                };
                let hinting = [Hinting::None, Hinting::Slight, Hinting::Strong][round % 3];
                let typeface = Typeface::of_one(face, &installed);

                let mut typesetter = Typesetter::new(
                    typeface.clone(),
                    Lettering {
                        hinting,
                        ..Lettering::of(20.0)
                    },
                );

                for cluster in ["a", "@", "8", "e\u{301}", "ffi"] {
                    typesetter.set(cluster, Manner::Plain, 2);
                }

                typesetter.set_joined("-> != ===", Manner::Plain);
                Prose::new(typeface).line("Settings", 13.0, Manner::Plain);
                done.send(()).unwrap();
            }
        });

        for round in 0..ROUNDS {
            assert_eq!(over.recv_timeout(LONGEST), Ok(()), "{round}");
        }
    }

    #[test]
    fn an_accent_the_font_lacks_asks_for_another_font_and_ignorables_do_not() {
        let fonts = Fonts::installed();
        let Some(mut typesetter) = typesetter(&fonts, 20.0) else {
            return;
        };

        assert_eq!(
            typesetter.set("a\u{10ffff}", Manner::Plain, 1),
            Set::NotInTheFont
        );

        for ignorable in ["a\u{200c}", "a\u{200d}", "a\u{fe0e}", "a\u{034f}"] {
            assert!(
                matches!(typesetter.set(ignorable, Manner::Plain, 1), Set::Glyph(_)),
                "{ignorable:?}"
            );
        }

        assert!(matches!(
            typesetter.set("e\u{0301}", Manner::Plain, 1),
            Set::Glyph(_)
        ));
    }

    fn sfnt(mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
        tables.sort_by_key(|(tag, _)| *tag);

        let count = tables.len() as u16;
        let mut out = Vec::new();

        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&count.to_be_bytes());
        out.extend_from_slice(&[0; 6]);

        let mut offset = 12 + tables.len() * 16;

        for (tag, data) in &tables {
            out.extend_from_slice(tag);
            out.extend_from_slice(&0u32.to_be_bytes());
            out.extend_from_slice(&(offset as u32).to_be_bytes());
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            offset += data.len().next_multiple_of(4);
        }

        for (_, data) in tables {
            out.extend_from_slice(&data);
            out.resize(out.len().next_multiple_of(4), 0);
        }

        out
    }

    fn base_tables() -> Vec<([u8; 4], Vec<u8>)> {
        let mut head = vec![0u8; 54];

        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[4..8].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5f0f_3cf5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        head[40..42].copy_from_slice(&1000i16.to_be_bytes());
        head[42..44].copy_from_slice(&1000i16.to_be_bytes());
        head[46..48].copy_from_slice(&8u16.to_be_bytes());
        head[48..50].copy_from_slice(&2i16.to_be_bytes());

        let mut hhea = vec![0u8; 36];

        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[4..6].copy_from_slice(&800i16.to_be_bytes());
        hhea[6..8].copy_from_slice(&(-200i16).to_be_bytes());
        hhea[10..12].copy_from_slice(&1000u16.to_be_bytes());
        hhea[16..18].copy_from_slice(&1000i16.to_be_bytes());
        hhea[18..20].copy_from_slice(&1i16.to_be_bytes());
        hhea[34..36].copy_from_slice(&2u16.to_be_bytes());

        let mut maxp = vec![0u8; 32];

        maxp[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        maxp[4..6].copy_from_slice(&2u16.to_be_bytes());
        maxp[6..8].copy_from_slice(&4u16.to_be_bytes());
        maxp[8..10].copy_from_slice(&1u16.to_be_bytes());

        let mut hmtx = Vec::new();

        for _ in 0..2 {
            hmtx.extend_from_slice(&1000u16.to_be_bytes());
            hmtx.extend_from_slice(&0i16.to_be_bytes());
        }

        let mut cmap = Vec::new();

        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&3u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&12u32.to_be_bytes());
        cmap.extend_from_slice(&4u16.to_be_bytes());
        cmap.extend_from_slice(&32u16.to_be_bytes());
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&4u16.to_be_bytes());
        cmap.extend_from_slice(&4u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&0x0041u16.to_be_bytes());
        cmap.extend_from_slice(&0xffffu16.to_be_bytes());
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&0x0041u16.to_be_bytes());
        cmap.extend_from_slice(&0xffffu16.to_be_bytes());
        cmap.extend_from_slice(&((1i16 - 0x0041i16) as u16).to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&0u16.to_be_bytes());

        vec![
            (*b"head", head),
            (*b"hhea", hhea),
            (*b"maxp", maxp),
            (*b"hmtx", hmtx),
            (*b"cmap", cmap),
        ]
    }

    fn colr_font(rgba: [u8; 4]) -> Vec<u8> {
        let mut tables = base_tables();

        let mut glyf = Vec::new();

        glyf.extend_from_slice(&1i16.to_be_bytes());
        glyf.extend_from_slice(&0i16.to_be_bytes());
        glyf.extend_from_slice(&0i16.to_be_bytes());
        glyf.extend_from_slice(&1000i16.to_be_bytes());
        glyf.extend_from_slice(&1000i16.to_be_bytes());
        glyf.extend_from_slice(&3u16.to_be_bytes());
        glyf.extend_from_slice(&0u16.to_be_bytes());
        glyf.extend_from_slice(&[1, 1, 1, 1]);

        for x in [0i16, 0, 1000, 0] {
            glyf.extend_from_slice(&x.to_be_bytes());
        }

        for y in [0i16, 1000, 0, -1000] {
            glyf.extend_from_slice(&y.to_be_bytes());
        }

        let half = (glyf.len() / 2) as u16;
        let mut loca = Vec::new();

        for value in [0u16, 0, half] {
            loca.extend_from_slice(&value.to_be_bytes());
        }

        let mut colr = Vec::new();

        colr.extend_from_slice(&0u16.to_be_bytes());
        colr.extend_from_slice(&1u16.to_be_bytes());
        colr.extend_from_slice(&14u32.to_be_bytes());
        colr.extend_from_slice(&20u32.to_be_bytes());
        colr.extend_from_slice(&1u16.to_be_bytes());
        colr.extend_from_slice(&1u16.to_be_bytes());
        colr.extend_from_slice(&0u16.to_be_bytes());
        colr.extend_from_slice(&1u16.to_be_bytes());
        colr.extend_from_slice(&1u16.to_be_bytes());
        colr.extend_from_slice(&0u16.to_be_bytes());

        let mut cpal = Vec::new();

        cpal.extend_from_slice(&0u16.to_be_bytes());
        cpal.extend_from_slice(&1u16.to_be_bytes());
        cpal.extend_from_slice(&1u16.to_be_bytes());
        cpal.extend_from_slice(&1u16.to_be_bytes());
        cpal.extend_from_slice(&14u32.to_be_bytes());
        cpal.extend_from_slice(&0u16.to_be_bytes());
        cpal.extend_from_slice(&[rgba[2], rgba[1], rgba[0], rgba[3]]);

        tables.push((*b"glyf", glyf));
        tables.push((*b"loca", loca));
        tables.push((*b"COLR", colr));
        tables.push((*b"CPAL", cpal));

        sfnt(tables)
    }

    fn png_of(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
        let crc32 = |bytes: &[u8]| {
            let mut crc = 0xffff_ffffu32;

            for byte in bytes {
                crc ^= u32::from(*byte);

                for _ in 0..8 {
                    crc = if crc & 1 != 0 {
                        (crc >> 1) ^ 0xedb8_8320
                    } else {
                        crc >> 1
                    };
                }
            }

            !crc
        };
        let chunk = |out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]| {
            let mut body = Vec::with_capacity(4 + data.len());

            body.extend_from_slice(kind);
            body.extend_from_slice(data);
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(&body);
            out.extend_from_slice(&crc32(&body).to_be_bytes());
        };

        let mut ihdr = Vec::new();

        ihdr.extend_from_slice(&width.to_be_bytes());
        ihdr.extend_from_slice(&height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);

        let stride = (width * 4) as usize;
        let mut raw = Vec::with_capacity(height as usize * (stride + 1));

        for row in rgba.chunks_exact(stride) {
            raw.push(0);
            raw.extend_from_slice(row);
        }

        let mut low = 1u32;
        let mut high = 0u32;

        for byte in &raw {
            low = (low + u32::from(*byte)) % 65_521;
            high = (high + low) % 65_521;
        }

        let len = raw.len() as u16;
        let mut zlib = Vec::with_capacity(raw.len() + 11);

        zlib.extend_from_slice(&[0x78, 0x01, 0x01]);
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw);
        zlib.extend_from_slice(&((high << 16) | low).to_be_bytes());

        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();

        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &zlib);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    fn sbix_font(ppem: u16, width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
        let mut tables = base_tables();
        let png = png_of(width, height, rgba);
        let mut sbix = Vec::new();

        sbix.extend_from_slice(&1u16.to_be_bytes());
        sbix.extend_from_slice(&1u16.to_be_bytes());
        sbix.extend_from_slice(&1u32.to_be_bytes());
        sbix.extend_from_slice(&12u32.to_be_bytes());
        sbix.extend_from_slice(&ppem.to_be_bytes());
        sbix.extend_from_slice(&72u16.to_be_bytes());
        sbix.extend_from_slice(&16u32.to_be_bytes());
        sbix.extend_from_slice(&16u32.to_be_bytes());
        sbix.extend_from_slice(&(24 + png.len() as u32).to_be_bytes());
        sbix.extend_from_slice(&0i16.to_be_bytes());
        sbix.extend_from_slice(&0i16.to_be_bytes());
        sbix.extend_from_slice(b"png ");
        sbix.extend_from_slice(&png);

        tables.push((*b"sbix", sbix));

        sfnt(tables)
    }

    fn synthetic_typesetter(font: Vec<u8>, pixels: f32) -> Typesetter {
        let installed = Installed {
            path: "synthetic".into(),
            index: 0,
            families: Vec::new(),
            weight: 400,
            is_slanted: false,
            is_monospaced: true,
        };
        let face = Face::of((font, 0), &installed, Manner::Plain, 400).unwrap();

        Typesetter::new(Typeface::of_one(face, &installed), Lettering::of(pixels))
    }

    #[test]
    fn lines_a_font_claims_to_be_thicker_than_its_cell_are_as_thick_as_the_cell() {
        let mut tables = base_tables();
        let mut post = vec![0u8; 32];

        post[0..4].copy_from_slice(&0x0003_0000u32.to_be_bytes());
        post[8..10].copy_from_slice(&i16::MIN.to_be_bytes());
        post[10..12].copy_from_slice(&i16::MAX.to_be_bytes());
        tables.push((*b"post", post));

        let metrics = synthetic_typesetter(sfnt(tables), 20.0).metrics();

        assert!(metrics.line <= metrics.cell.height.get(), "{metrics:?}");
        assert!(
            metrics.underline <= metrics.cell.height.get(),
            "{metrics:?}"
        );
    }

    #[test]
    fn a_picture_claiming_more_than_its_strike_allows_is_not_decoded() {
        let rgba = [255, 255, 255, 255].repeat(100 * 100);
        let mut too_large = synthetic_typesetter(sbix_font(16, 100, 100, &rgba), 16.0);

        assert_eq!(too_large.set("A", Manner::Plain, 1), Set::Blank);

        for claimed in [u32::from(u16::MAX), u32::MAX] {
            let mut font = sbix_font(16, 16, 16, &[255; 4 * 16 * 16]);

            let header = font.windows(4).position(|bytes| bytes == b"IHDR").unwrap();

            font[header + 4..header + 8].copy_from_slice(&claimed.to_be_bytes());
            font[header + 8..header + 12].copy_from_slice(&claimed.to_be_bytes());

            let mut claiming = synthetic_typesetter(font, 16.0);

            assert_eq!(claiming.set("A", Manner::Plain, 1), Set::Blank);
        }
    }

    #[test]
    fn a_colr_glyph_is_converted_to_linear_premultiplied_srgb() {
        let mut white = synthetic_typesetter(colr_font([255, 255, 255, 128]), 20.0);

        let Set::Glyph(glyph) = white.set("A", Manner::Plain, 1) else {
            panic!("no COLR glyph");
        };
        let middle = ((glyph.height / 2) * glyph.width + glyph.width / 2) as usize * 4;

        let pixel: [u8; 4] = glyph.pixels[middle..middle + 4].try_into().unwrap();

        assert_eq!(glyph.ink, Ink::LinearPremultipliedSrgb);
        assert!(pixel[3].abs_diff(126) <= 2, "{pixel:?}");
        assert!(pixel[0].abs_diff(187) <= 2, "{pixel:?}");
        assert_eq!(pixel[0], pixel[1]);
        assert_eq!(pixel[0], pixel[2]);

        let mut amber = synthetic_typesetter(colr_font([180, 120, 60, 128]), 20.0);

        let Set::Glyph(glyph) = amber.set("A", Manner::Plain, 1) else {
            panic!("no COLR glyph");
        };
        let middle = ((glyph.height / 2) * glyph.width + glyph.width / 2) as usize * 4;

        let pixel: [u8; 4] = glyph.pixels[middle..middle + 4].try_into().unwrap();

        assert_eq!(glyph.ink, Ink::LinearPremultipliedSrgb);
        assert!(pixel[0].abs_diff(131) <= 2, "{pixel:?}");
        assert!(pixel[1].abs_diff(86) <= 2, "{pixel:?}");
        assert!(pixel[2].abs_diff(41) <= 2, "{pixel:?}");
        assert!(pixel[3].abs_diff(126) <= 2, "{pixel:?}");
    }

    #[test]
    fn a_colour_bitmap_glyph_is_converted_to_linear_premultiplied_srgb() {
        let rgba = [255, 255, 255, 128].repeat(16 * 16);
        let mut unscaled = synthetic_typesetter(sbix_font(16, 16, 16, &rgba), 16.0);

        let Set::Glyph(glyph) = unscaled.set("A", Manner::Plain, 1) else {
            panic!("no bitmap glyph");
        };
        let middle = ((glyph.height / 2) * glyph.width + glyph.width / 2) as usize * 4;

        let pixel: [u8; 4] = glyph.pixels[middle..middle + 4].try_into().unwrap();

        assert_eq!(glyph.ink, Ink::LinearPremultipliedSrgb);
        assert_eq!(pixel, [188, 188, 188, 128]);

        let scaled_rgba = [255, 255, 255, 128].repeat(32 * 32);
        let mut scaled = synthetic_typesetter(sbix_font(32, 32, 32, &scaled_rgba), 16.0);

        let Set::Glyph(glyph) = scaled.set("A", Manner::Plain, 1) else {
            panic!("no scaled bitmap glyph");
        };
        let middle = ((glyph.height / 2) * glyph.width + glyph.width / 2) as usize * 4;

        let pixel: [u8; 4] = glyph.pixels[middle..middle + 4].try_into().unwrap();

        assert_eq!(glyph.ink, Ink::LinearPremultipliedSrgb);
        assert!(pixel[0].abs_diff(188) <= 2, "{pixel:?}");
        assert!(pixel[3].abs_diff(128) <= 2, "{pixel:?}");
    }
}
