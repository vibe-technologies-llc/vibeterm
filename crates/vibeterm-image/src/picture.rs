use vibeterm_core::PixelSize;

use crate::{Error, Result};

const LONGEST_SIDE: u32 = 10_000;
const RGB_BYTES: usize = 3;
const RGBA_BYTES: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    size: PixelSize,
    rgba: Vec<u8>,
}

impl Picture {
    pub fn from_rgba(size: PixelSize, rgba: Vec<u8>) -> Result<Self> {
        held_to_its_size(size, rgba.len(), RGBA_BYTES)?;

        Ok(Self { size, rgba })
    }

    pub fn from_rgb(size: PixelSize, rgb: &[u8]) -> Result<Self> {
        held_to_its_size(size, rgb.len(), RGB_BYTES)?;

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

pub(crate) fn of_possible_sides(size: PixelSize) -> Result<()> {
    let PixelSize { width, height } = size;
    let sides = 1..=LONGEST_SIDE;

    if !sides.contains(&width) || !sides.contains(&height) {
        return Err(Error::SizeOutOfRange {
            width,
            height,
            most: LONGEST_SIDE,
        });
    }

    Ok(())
}

fn held_to_its_size(size: PixelSize, found: usize, bytes_a_pixel: usize) -> Result<()> {
    of_possible_sides(size)?;

    let expected = size.width as usize * size.height as usize * bytes_a_pixel;

    if found != expected {
        return Err(Error::WrongLength { expected, found });
    }

    Ok(())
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
    fn bytes_that_are_not_as_many_as_the_size_says_are_never_widened() {
        let size = PixelSize {
            width: 2,
            height: 1,
        };

        assert!(matches!(
            Picture::from_rgb(size, &[0; 7]),
            Err(Error::WrongLength {
                expected: 6,
                found: 7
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
