use std::ops::Range;

#[repr(u32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Paint {
    #[default]
    Fill = 0,
    Coverage = 1,
    Coloured = 2,
    Picture = 3,
    Shadow = 4,
    Line = 5,
    Border = 6,
    Smear = 7,
    Light = 8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quad {
    pub at: [f32; 2],
    pub size: [f32; 2],
    pub from: [f32; 4],
    pub colour: [u8; 4],
    pub behind: [u8; 4],
    pub paint: Paint,
    pub extra: f32,
}

impl Quad {
    pub const NOTHING: Self = Self {
        at: [0.0; 2],
        size: [0.0; 2],
        from: [0.0; 4],
        colour: [0; 4],
        behind: [0; 4],
        paint: Paint::Fill,
        extra: 0.0,
    };
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub screen: [f32; 2],
    pub window_at: [f32; 2],
    pub window_size: [f32; 2],
    pub radius: f32,
    pub cell_width: f32,
    pub moved: [f32; 2],
}

impl Look {
    pub(crate) fn bytes(&self) -> [u8; size_of::<Self>()] {
        let parts = [
            self.screen[0],
            self.screen[1],
            self.window_at[0],
            self.window_at[1],
            self.window_size[0],
            self.window_size[1],
            self.radius,
            self.cell_width,
            self.moved[0],
            self.moved[1],
        ];
        let mut bytes = [0; size_of::<Self>()];

        for (place, part) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(parts) {
            place.copy_from_slice(&part.to_ne_bytes());
        }

        bytes
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clip {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct PictureId(pub(crate) u64);

#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    pub quads: Range<u32>,
    pub picture: Option<PictureId>,
    pub clip: Option<Clip>,
    pub moved: [f32; 2],
}

#[cfg(test)]
mod tests {
    use super::{Look, Quad};

    #[test]
    fn a_quad_is_laid_out_as_the_shader_reads_it() {
        assert_eq!(size_of::<Quad>(), 48);
        assert_eq!(align_of::<Quad>(), 4);
        assert_eq!(std::mem::offset_of!(Quad, from), 16);
        assert_eq!(std::mem::offset_of!(Quad, colour), 32);
        assert_eq!(std::mem::offset_of!(Quad, extra), 44);
        assert_eq!(size_of::<Look>(), 40);
    }
}
