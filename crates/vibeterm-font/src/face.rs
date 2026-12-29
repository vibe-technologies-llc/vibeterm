use std::{fmt, fs};

use swash::{CacheKey, FontRef, Setting, tag_from_bytes};

use crate::{Error, Result, fonts::Installed};

const BOLD_ENOUGH: u16 = 600;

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
    data: Vec<u8>,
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
        let data = fs::read(path).map_err(|source| Error::Read {
            path: path.clone(),
            source,
        })?;
        let not_a_font = || Error::NotAFont { path: path.clone() };

        let font = FontRef::from_index(&data, installed.index).ok_or_else(not_a_font)?;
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

        Ok(Self {
            index: installed.index as u32,
            offset,
            key,
            is_coloured,
            weight,
            is_thickened: manner.is_bold() && wanted >= BOLD_ENOUGH && !is_heavy && !is_coloured,
            is_slanted: manner.is_italic() && !installed.is_slanted && !is_coloured,
            data,
        })
    }

    #[cfg(test)]
    pub(crate) fn data(&self) -> &[u8] {
        &self.data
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

    pub(crate) fn variations(&self) -> impl Iterator<Item = Setting<f32>> + Clone + use<> {
        self.weight.into_iter().map(|weight| Setting {
            tag: tag_from_bytes(b"wght"),
            value: weight,
        })
    }

    pub(crate) fn has(&self, letter: char) -> bool {
        self.font().charmap().map(letter) != 0
    }
}
