use vibeterm_core::PixelSize;

use crate::{Error, Result};

const LONGEST_SIDE: u32 = 10_000;
const BYTES_A_PIXEL: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    size: PixelSize,
    rgba: Vec<u8>,
}

impl Picture {
    pub fn from_rgba(size: PixelSize, rgba: Vec<u8>) -> Result<Self> {
        let PixelSize { width, height } = size;
        let sides = 1..=LONGEST_SIDE;

        if !sides.contains(&width) || !sides.contains(&height) {
            return Err(Error::SizeOutOfRange {
                width,
                height,
                most: LONGEST_SIDE,
            });
        }

        let expected = width as usize * height as usize * BYTES_A_PIXEL;

        if rgba.len() != expected {
            return Err(Error::WrongLength {
                expected,
                found: rgba.len(),
            });
        }

        Ok(Self { size, rgba })
    }

    pub fn from_rgb(size: PixelSize, rgb: &[u8]) -> Result<Self> {
        let rgba = rgb
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[0], pixel[1], pixel[2], u8::MAX])
            .collect();

        Self::from_rgba(size, rgba)
    }

    pub fn size(&self) -> PixelSize {
        self.size
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::PixelSize;

    use super::Picture;
    use crate::Error;

    fn of(width: u32, height: u32, bytes: usize) -> crate::Result<Picture> {
        Picture::from_rgba(PixelSize { width, height }, vec![0; bytes])
    }

    #[test]
    fn a_picture_holds_as_many_bytes_as_its_size_says() {
        let picture = of(3, 2, 24).unwrap();

        assert_eq!(picture.rgba().len(), 24);
        assert!(matches!(
            of(3, 2, 18),
            Err(Error::WrongLength {
                expected: 24,
                found: 18
            })
        ));
    }

    #[test]
    fn a_size_no_picture_has_is_refused_before_its_bytes_are_counted() {
        for (width, height) in [(0, 1), (1, 0), (u32::MAX, u32::MAX), (10_001, 1)] {
            assert!(matches!(
                of(width, height, 0),
                Err(Error::SizeOutOfRange { .. })
            ));
        }
    }
}
