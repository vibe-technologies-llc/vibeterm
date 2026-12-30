use std::{
    fmt, fs,
    sync::{Arc, OnceLock},
};

use harfrust::{Font, Tag, font::Blob};
use skrifa::{
    GlyphId, MetadataProvider,
    bitmap::{BitmapData, BitmapFormat, BitmapStrikes},
    instance::Size,
};
use swash::{CacheKey, FontRef, Setting, tag_from_bytes};

use crate::{
    Error, Result,
    fonts::{Installed, is_ignorable},
    sfnt::face_out_of_a_collection,
    typesetter::WIDTH_IS_THAT_OF,
};

const BOLD_ENOUGH: u16 = 600;
const LEAST_OF_THE_SIZE: f32 = 1.0 / 8.0;
const MOST_TIMES_THE_SIZE: f32 = 4.0;
const MOST_TIMES_ITS_STRIKE: f32 = 4.0;
const WIDEST_PICTURE: f32 = 2048.0;

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Manner {
    #[default]
    Plain,
    Bold,
    Italic,
    BoldItalic,
}

impl Manner {
    pub const ALL: [Self; 4] = [Self::Plain, Self::Bold, Self::Italic, Self::BoldItalic];

    pub const fn of(is_bold: bool, is_italic: bool) -> Self {
        match (is_bold, is_italic) {
            (false, false) => Self::Plain,
            (true, false) => Self::Bold,
            (false, true) => Self::Italic,
            (true, true) => Self::BoldItalic,
        }
    }

    pub const fn is_bold(self) -> bool {
        matches!(self, Self::Bold | Self::BoldItalic)
    }

    pub const fn is_italic(self) -> bool {
        matches!(self, Self::Italic | Self::BoldItalic)
    }
}

pub struct Face {
    data: Arc<Vec<u8>>,
    shaping: OnceLock<Option<Font>>,
    index: u32,
    offset: u32,
    key: CacheKey,
    is_coloured: bool,
    pub(crate) weight: Option<f32>,
    pub(crate) is_thickened: bool,
    pub(crate) is_slanted: bool,
}

impl fmt::Debug for Face {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Face")
            .field("bytes", &self.data.len())
            .field("weight", &self.weight)
            .field("is_coloured", &self.is_coloured)
            .finish_non_exhaustive()
    }
}

impl Face {
    pub(crate) fn read(installed: &Installed, manner: Manner, wanted: u16) -> Result<Self> {
        let path = &installed.path;
        let read = || match face_out_of_a_collection(path, installed.index)? {
            Some(face) => Ok((face, 0)),
            None => Ok((fs::read(path)?, installed.index)),
        };

        let data = read().map_err(|source| Error::Read {
            path: path.clone(),
            source,
        })?;

        Self::of(data, installed, manner, wanted)
            .ok_or_else(|| Error::NotAFont { path: path.clone() })
    }

    pub(crate) fn of(
        (data, index): (Vec<u8>, usize),
        installed: &Installed,
        manner: Manner,
        wanted: u16,
    ) -> Option<Self> {
        let font = FontRef::from_index(&data, index)?;
        let offset = font.offset;
        let key = font.key;
        let has_table = |tag: &[u8; 4]| font.table(tag_from_bytes(tag)).is_some();
        let is_coloured = has_table(b"CBDT") || has_table(b"COLR") || has_table(b"sbix");

        let weight = font
            .variations()
            .find_by_tag(tag_from_bytes(b"wght"))
            .map(|axis| f32::from(wanted).clamp(axis.min_value(), axis.max_value()));

        let is_heavy = weight.map_or(installed.weight >= BOLD_ENOUGH, |weight| {
            weight >= f32::from(BOLD_ENOUGH)
        });

        Some(Self {
            index: index as u32,
            offset,
            key,
            is_coloured,
            weight,
            is_thickened: manner.is_bold() && wanted >= BOLD_ENOUGH && !is_heavy && !is_coloured,
            is_slanted: manner.is_italic() && !installed.is_slanted && !is_coloured,
            data: Arc::new(data),
            shaping: OnceLock::new(),
        })
    }

    #[cfg(test)]
    pub(crate) fn data(&self) -> &[u8] {
        &self.data
    }

    pub(crate) fn gives_a_cell_of_a_usable_size(&self) -> bool {
        const AT_A_SIZE_OF: f32 = 1.0;

        let font = self.font();
        let coords: Vec<_> = font
            .variations()
            .normalized_coords(self.variations())
            .collect();

        let lines = font.metrics(&coords).scale(AT_A_SIZE_OF);
        let width = font
            .glyph_metrics(&coords)
            .scale(AT_A_SIZE_OF)
            .advance_width(font.charmap().map(WIDTH_IS_THAT_OF));
        let height = lines.ascent + lines.descent + lines.leading;

        let usable = LEAST_OF_THE_SIZE..=MOST_TIMES_THE_SIZE;
        let parts = [lines.ascent, lines.descent, lines.leading];

        usable.contains(&width)
            && usable.contains(&height)
            && lines.ascent > 0.0
            && parts.iter().all(|part| part.abs() <= MOST_TIMES_THE_SIZE)
    }

    pub(crate) fn claims_no_picture_too_large_to_decode(&self, glyph: u16) -> bool {
        let Some(font) = self.outlines() else {
            return true;
        };
        let glyph = GlyphId::new(u32::from(glyph));

        [BitmapFormat::Sbix, BitmapFormat::Cbdt]
            .into_iter()
            .filter_map(|format| BitmapStrikes::with_format(&font, format))
            .flat_map(|strikes| strikes.iter())
            .filter_map(|strike| Some((strike.ppem(), strike.get(glyph)?)))
            .all(|(ppem, picture)| {
                let most = (ppem * MOST_TIMES_ITS_STRIKE).min(WIDEST_PICTURE);
                let sides = match picture.data {
                    BitmapData::Png(png) => sides_said_by_a_png(png),

                    BitmapData::Bgra(_) | BitmapData::Mask(_) => {
                        Some((picture.width, picture.height))
                    }
                };

                sides.is_some_and(|(width, height)| width.max(height) as f32 <= most)
            })
    }

    pub fn is_coloured(&self) -> bool {
        self.is_coloured
    }

    pub(crate) fn font(&self) -> FontRef<'_> {
        FontRef {
            data: &self.data,
            offset: self.offset,
            key: self.key,
        }
    }

    pub(crate) fn outlines(&self) -> Option<skrifa::FontRef<'_>> {
        skrifa::FontRef::from_index(&self.data, self.index).ok()
    }

    pub(crate) fn shaping(&self) -> Option<&Font> {
        self.shaping
            .get_or_init(|| {
                let font = Font::new(Blob::Shared(Arc::clone(&self.data) as _), self.index)?;
                let Some(weight) = self.weight else {
                    return Some(font);
                };

                Some(
                    font.instance_builder()
                        .variations([(Tag::new(b"wght"), weight)])
                        .build(),
                )
            })
            .as_ref()
    }

    pub(crate) fn capital_at(&self, pixels: f32) -> Option<f32> {
        const A_CAPITAL: char = 'H';

        let font = self.outlines()?;
        let location = font
            .axes()
            .location(self.weight.map(|weight| ("wght", weight)));
        let letter = font.charmap().map(A_CAPITAL)?;

        font.glyph_metrics(Size::new(pixels), &location)
            .bounds(letter)
            .map(|bounds| bounds.y_max)
            .filter(|height| *height > 0.0)
    }

    pub(crate) fn variations(&self) -> impl Iterator<Item = Setting<f32>> + Clone + use<> {
        self.weight.into_iter().map(|weight| Setting {
            tag: tag_from_bytes(b"wght"),
            value: weight,
        })
    }

    pub fn has(&self, letter: char) -> bool {
        self.font().charmap().map(letter) != 0
    }

    pub fn has_all_seen_of(&self, cluster: &str) -> bool {
        cluster
            .chars()
            .all(|letter| is_ignorable(letter) || self.has(letter))
    }
}

fn sides_said_by_a_png(png: &[u8]) -> Option<(u32, u32)> {
    const WHERE_THE_SIDES_ARE: usize = 16;

    let (width, rest) = png.get(WHERE_THE_SIDES_ARE..)?.split_first_chunk()?;
    let height = rest.first_chunk()?;

    Some((u32::from_be_bytes(*width), u32::from_be_bytes(*height)))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, OnceLock};

    use swash::tag_from_bytes;

    use super::{Face, Manner};
    use crate::{Fonts, Lettering, typesetter::measured};

    const PIXELS: f32 = 40.0;

    fn without_a_capital_said(face: &Face) -> Option<Face> {
        const VERSION_BEFORE_CAPITALS_WERE_SAID: [u8; 2] = [0, 1];

        let table = face.font().table(tag_from_bytes(b"OS/2"))?;
        let start = table.as_ptr().addr() - face.data.as_ptr().addr();
        let mut data = face.data.to_vec();

        data[start..start + 2].copy_from_slice(&VERSION_BEFORE_CAPITALS_WERE_SAID);

        Some(Face {
            data: Arc::new(data),
            shaping: OnceLock::new(),
            ..*face
        })
    }

    #[test]
    fn capitals_are_as_tall_as_they_are_drawn_whatever_the_font_says_of_them() {
        let fonts = Fonts::installed();

        for typeface in [fonts.interface(), fonts.monospace().ok()]
            .into_iter()
            .flatten()
        {
            let face = typeface.face(Manner::Plain);
            let Some(silent) = without_a_capital_said(face) else {
                continue;
            };
            let capital = |face| measured(face, Lettering::of(PIXELS)).capital;

            assert_eq!(silent.font().metrics(&[]).cap_height, 0.0);
            assert_eq!(capital(&silent), capital(face));
            assert!((20..=36).contains(&capital(face)), "{}", capital(face));
        }
    }
}
