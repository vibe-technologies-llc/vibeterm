use std::{collections::HashMap, sync::Arc};

use vibeterm_font::{Fonts, Hinting, Lettering, Prose, Styles, Typeface, Weights, pixels_of};
use vibeterm_ui::Lettered;
use vibeterm_vk::Sheet;

use crate::glyphs::Glyphs;

const PIXELS_OF_A_NAME: f32 = 14.0;
const MOST_SPECIMENS: usize = 4;

pub struct Voice {
    pub prose: Prose,
    pub glyphs: Glyphs,
    pub pixels: f32,
}

struct Specimen {
    lettered: Lettered,
    glyphs: Glyphs,
}

pub struct Samples {
    fonts: Arc<Fonts>,
    hinting: Hinting,
    scale: f32,
    names: HashMap<Arc<str>, Option<Voice>>,
    specimens: Vec<Specimen>,
    is_used: bool,
}

impl Samples {
    pub fn new(fonts: &Arc<Fonts>, hinting: Hinting, scale: f32) -> Self {
        Self {
            fonts: Arc::clone(fonts),
            hinting,
            scale,
            names: HashMap::new(),
            specimens: Vec::new(),
            is_used: false,
        }
    }

    pub fn voice_of(&mut self, family: &Arc<str>) -> Option<&mut Voice> {
        self.is_used = true;

        if !self.names.contains_key(family) {
            let pixels = PIXELS_OF_A_NAME * self.scale;
            let lettering = Lettering {
                hinting: self.hinting,
                ..Lettering::of(pixels)
            };

            let voice = self.fonts.family(family).ok().map(|typeface| Voice {
                glyphs: self.glyphs(typeface.clone(), lettering, false),
                prose: Prose::new(typeface),
                pixels,
            });

            self.names.insert(Arc::clone(family), voice);
        }

        self.names.get_mut(family).and_then(Option::as_mut)
    }

    pub fn specimen_of(&mut self, lettered: &Lettered, or_else: &Typeface) -> &mut Glyphs {
        self.is_used = true;

        let place = self
            .specimens
            .iter()
            .position(|specimen| specimen.lettered == *lettered)
            .unwrap_or_else(|| {
                let styles = Styles {
                    bold: lettered.bold.as_deref().map(str::to_owned),
                    weights: Weights {
                        plain: lettered.weight,
                        bold: lettered.bold_weight,
                    },
                    ..Styles::default()
                };
                let typeface = self
                    .fonts
                    .family_in(&lettered.family, &styles)
                    .unwrap_or_else(|_| or_else.clone())
                    .with_features(&lettered.features);
                let spaced = |spacing: f32| (spacing * self.scale).round() as i32;
                let lettering = Lettering {
                    pixels: pixels_of(lettered.points, self.scale),
                    hinting: self.hinting,
                    letter_spacing: spaced(lettered.letter_spacing),
                    line_spacing: spaced(lettered.line_spacing),
                };

                if self.specimens.len() == MOST_SPECIMENS {
                    self.specimens.remove(0);
                }

                self.specimens.push(Specimen {
                    lettered: lettered.clone(),
                    glyphs: self.glyphs(typeface, lettering, lettered.joins),
                });
                self.specimens.len() - 1
            });

        &mut self.specimens[place].glyphs
    }

    fn glyphs(&self, typeface: Typeface, lettering: Lettering, joins: bool) -> Glyphs {
        Glyphs::new(Arc::clone(&self.fonts), typeface, lettering, joins)
    }

    pub fn forget_page(&mut self, sheet: Sheet, page: u32) {
        let voices = self.names.values_mut().flatten();

        for glyphs in voices.map(|voice| &mut voice.glyphs).chain(
            self.specimens
                .iter_mut()
                .map(|specimen| &mut specimen.glyphs),
        ) {
            glyphs.forget_page(sheet, page);
        }
    }

    pub fn end_a_frame(&mut self) {
        if !std::mem::take(&mut self.is_used) {
            self.names = HashMap::new();
            self.specimens = Vec::new();
        }
    }
}
