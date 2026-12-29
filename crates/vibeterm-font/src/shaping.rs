use harfrust::{Buffer, Feature, GlyphInfo, ShapeOptions, ShaperFont, shape};

use crate::Face;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaped {
    pub glyph: u16,
    pub from: usize,
    pub x: f32,
    pub y: f32,
    pub advance: f32,
}

#[derive(Default)]
pub struct Shaper {
    buffer: Buffer,
}

impl Shaper {
    pub fn shaped(
        &mut self,
        face: &Face,
        text: &str,
        pixels: f32,
        features: &[Feature],
    ) -> Vec<Shaped> {
        let Some(font) = face.shaping() else {
            return Vec::new();
        };

        let share = pixels / f32::from(font.units_per_em().max(1));

        self.buffer.reset();
        self.buffer.push_str(text);
        self.buffer.guess_segment_properties();

        let options = ShapeOptions::new().features(features);

        if shape(&ShaperFont::new(font), &mut self.buffer, options).is_err() {
            return Vec::new();
        }

        self.buffer
            .glyph_infos()
            .iter()
            .zip(self.buffer.glyph_positions())
            .map(
                |(
                    GlyphInfo {
                        glyph_id, cluster, ..
                    },
                    at,
                )| Shaped {
                    glyph: u16::try_from(*glyph_id).unwrap_or_default(),
                    from: *cluster as usize,
                    x: at.x_offset as f32 * share,
                    y: at.y_offset as f32 * share,
                    advance: at.x_advance as f32 * share,
                },
            )
            .collect()
    }
}
