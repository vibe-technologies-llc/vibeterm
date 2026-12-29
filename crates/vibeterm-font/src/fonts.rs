use std::num::NonZeroU32;

use fontdb::{Database, Family, ID, Query, Style, Weight};
use swash::FontRef;
use vibeterm_core::CellSize;

use crate::{Error, Result};

const WIDTH_IS_THAT_OF: char = '0';
const A_LETTER: char = 'M';
const NOT_IN_THE_FONT: u16 = 0;

#[derive(Debug, Default)]
pub struct Fonts {
    installed: Database,
}

impl Fonts {
    pub fn installed() -> Self {
        let mut installed = Database::new();

        installed.load_system_fonts();

        Self { installed }
    }

    pub fn family(&self, family: &str) -> Result<Face> {
        let found = self.queried(Family::Name(family));

        self.read(found.ok_or_else(|| Error::FamilyMissing {
            family: family.to_owned(),
        })?)
    }

    pub fn monospace(&self) -> Result<Face> {
        let upright = self
            .installed
            .faces()
            .filter(|face| face.monospaced && face.style == Style::Normal)
            .filter(|face| face.weight == Weight::NORMAL)
            .map(|face| face.id);

        let found = self
            .queried(Family::Monospace)
            .into_iter()
            .chain(upright)
            .find(|id| self.writes_letters(*id));

        self.read(found.ok_or(Error::NoMonospace)?)
    }

    fn writes_letters(&self, id: ID) -> bool {
        self.installed
            .with_face_data(id, |data, index| {
                FontRef::from_index(data, index as usize)
                    .is_some_and(|font| font.charmap().map(A_LETTER) != NOT_IN_THE_FONT)
            })
            .unwrap_or(false)
    }

    fn queried(&self, family: Family<'_>) -> Option<ID> {
        self.installed.query(&Query {
            families: &[family],
            ..Query::default()
        })
    }

    fn read(&self, id: ID) -> Result<Face> {
        let family = self
            .installed
            .face(id)
            .and_then(|face| face.families.first())
            .map(|(name, _)| name.clone())
            .unwrap_or_default();

        self.installed
            .with_face_data(id, |data, index| (data.to_vec(), index as usize))
            .filter(|(data, index)| FontRef::from_index(data, *index).is_some())
            .map(|(data, index)| Face {
                family: family.clone(),
                data,
                index,
            })
            .ok_or(Error::Unreadable { family })
    }
}

#[derive(Clone, Debug)]
pub struct Face {
    pub family: String,
    data: Vec<u8>,
    index: usize,
}

impl Face {
    pub fn cell(&self, pixels_an_em: f32) -> Result<CellSize> {
        let font =
            FontRef::from_index(&self.data, self.index).ok_or_else(|| Error::Unreadable {
                family: self.family.clone(),
            })?;

        let lines = font.metrics(&[]).scale(pixels_an_em);
        let letter = font.charmap().map(WIDTH_IS_THAT_OF);
        let width = font
            .glyph_metrics(&[])
            .scale(pixels_an_em)
            .advance_width(letter);

        Ok(CellSize {
            width: whole_pixels(width.round()),
            height: whole_pixels((lines.ascent + lines.descent + lines.leading).ceil()),
        })
    }
}

fn whole_pixels(length: f32) -> NonZeroU32 {
    NonZeroU32::new(length as u32).unwrap_or(NonZeroU32::MIN)
}

#[cfg(test)]
mod tests {
    use std::env;

    use fontdb::{Database, Family, Query};

    use super::Fonts;
    use crate::Error;

    fn is_required() -> bool {
        env::var_os("VIBETERM_FONT_TESTS").is_some_and(|said| said == "required")
    }

    #[test]
    fn a_machine_without_fonts_is_told_apart_from_a_family_it_lacks() {
        let none = Fonts::default();

        assert_eq!(none.monospace().unwrap_err(), Error::NoMonospace);
        assert_eq!(
            none.family("Iosevka").unwrap_err(),
            Error::FamilyMissing {
                family: "Iosevka".to_owned()
            }
        );
    }

    #[test]
    fn an_emoji_font_is_never_the_monospace_one_though_it_says_it_is() {
        let mut fonts = Fonts::installed();

        let emoji = fonts.installed.query(&Query {
            families: &[Family::Name("Noto Color Emoji")],
            ..Query::default()
        });

        let Some(emoji) = emoji else {
            assert!(!is_required());

            return;
        };

        let face = fonts.installed.face(emoji).unwrap().clone();

        assert!(face.monospaced);

        fonts.installed = Database::new();
        fonts.installed.push_face_info(face);

        assert_eq!(fonts.monospace().unwrap_err(), Error::NoMonospace);
    }

    #[test]
    fn a_cell_grows_with_the_font_and_is_taller_than_wide() {
        let face = match Fonts::installed().monospace() {
            Err(Error::NoMonospace) if !is_required() => return,
            found => found.unwrap(),
        };

        let small = face.cell(16.0).unwrap();
        let large = face.cell(32.0).unwrap();

        assert!(small.height > small.width);
        assert!(large.height > small.height);
        assert!(large.width > small.width);
    }
}
