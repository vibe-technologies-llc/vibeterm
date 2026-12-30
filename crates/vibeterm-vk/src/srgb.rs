use std::sync::LazyLock;

static LINEAR_PREMULTIPLIED: LazyLock<Box<[[u8; 256]; 256]>> = LazyLock::new(|| {
    let mut linear = [0.0; 256];

    for (channel, slot) in linear.iter_mut().enumerate() {
        *slot = to_linear(channel as f64 / 255.0);
    }

    let mut table: Box<[[u8; 256]; 256]> =
        vec![[0u8; 256]; 256].into_boxed_slice().try_into().unwrap();

    for (alpha, row) in table.iter_mut().enumerate() {
        let share = alpha as f64 / 255.0;

        for (channel, slot) in row.iter_mut().enumerate() {
            *slot = (from_linear(linear[channel] * share) * 255.0).round() as u8;
        }
    }

    table
});

pub(crate) fn needs_premultiplying(rgba: &[u8]) -> bool {
    rgba.as_chunks::<4>()
        .0
        .iter()
        .any(|&[red, green, blue, alpha]| {
            alpha != u8::MAX && (alpha != 0 || (red | green | blue) != 0)
        })
}

pub(crate) fn premultiply_straight_into(source: &[u8], destination: &mut [u8]) {
    let table = &*LINEAR_PREMULTIPLIED;
    let source = source.as_chunks::<4>().0;
    let destination = destination.as_chunks_mut::<4>().0;

    for (&[red, green, blue, alpha], out) in source.iter().zip(destination) {
        *out = match alpha {
            0 => [0; 4],
            u8::MAX => [red, green, blue, u8::MAX],

            alpha => {
                let row = &table[usize::from(alpha)];

                [
                    row[usize::from(red)],
                    row[usize::from(green)],
                    row[usize::from(blue)],
                    alpha,
                ]
            }
        };
    }
}

fn to_linear(value: f64) -> f64 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn from_linear(value: f64) -> f64 {
    if value <= 0.0031308 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::{needs_premultiplying, premultiply_straight_into};

    #[test]
    fn opaque_and_clear_black_pixels_need_no_premultiplying() {
        assert!(!needs_premultiplying(&[255, 10, 20, 255, 0, 0, 0, 0]));
        assert!(needs_premultiplying(&[255, 10, 20, 128]));
        assert!(needs_premultiplying(&[255, 0, 0, 0]));
    }

    #[test]
    fn straight_srgb_premultiplies_in_linear_light_and_zeroes_clear_pixels() {
        let source = [255, 255, 255, 128, 255, 100, 50, 0, 12, 134, 210, 255];
        let mut out = [0; 12];

        premultiply_straight_into(&source, &mut out);

        assert_eq!(&out[0..4], &[188, 188, 188, 128]);
        assert_eq!(&out[4..8], &[0, 0, 0, 0]);
        assert_eq!(&out[8..12], &[12, 134, 210, 255]);
    }
}
