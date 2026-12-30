use std::sync::LazyLock;

static TO_LINEAR: LazyLock<[f64; 256]> = LazyLock::new(|| {
    let mut table = [0.0; 256];

    for (channel, slot) in table.iter_mut().enumerate() {
        *slot = to_linear(channel as f64 / 255.0);
    }

    table
});

static FROM_STRAIGHT: LazyLock<Box<[[u8; 256]; 256]>> = LazyLock::new(|| {
    let linear = &*TO_LINEAR;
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

static FROM_SRGB_PREMULTIPLIED: LazyLock<Box<[[u8; 256]; 256]>> = LazyLock::new(|| {
    let mut table: Box<[[u8; 256]; 256]> =
        vec![[0u8; 256]; 256].into_boxed_slice().try_into().unwrap();

    for (alpha, row) in table.iter_mut().enumerate() {
        if alpha == 0 {
            continue;
        }

        if alpha == usize::from(u8::MAX) {
            for (channel, slot) in row.iter_mut().enumerate() {
                *slot = channel as u8;
            }

            continue;
        }

        let share = alpha as f64 / 255.0;

        for (channel, slot) in row.iter_mut().enumerate() {
            let straight = (channel as f64 / alpha as f64).min(1.0);

            *slot = (from_linear(to_linear(straight) * share) * 255.0).round() as u8;
        }
    }

    table
});

pub(crate) fn premultiply_straight(pixels: &mut [u8]) {
    remap(pixels, &FROM_STRAIGHT);
}

pub(crate) fn premultiply_from_srgb_premultiplied(pixels: &mut [u8]) {
    remap(pixels, &FROM_SRGB_PREMULTIPLIED);
}

pub(crate) fn lay_over_linear_premultiplied(under: &mut [u8; 4], over: [u8; 4]) {
    if over[3] == 0 {
        return;
    }

    if over[3] == u8::MAX || under[3] == 0 {
        *under = over;
        return;
    }

    let linear = &*TO_LINEAR;
    let rest = f64::from(u8::MAX - over[3]) / 255.0;

    for channel in 0..3 {
        let sum = linear[usize::from(over[channel])] + linear[usize::from(under[channel])] * rest;

        under[channel] = (from_linear(sum.min(1.0)) * 255.0).round() as u8;
    }

    under[3] = (f64::from(over[3]) + f64::from(under[3]) * rest)
        .round()
        .min(255.0) as u8;
}

fn remap(pixels: &mut [u8], table: &[[u8; 256]; 256]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let [red, green, blue, alpha] = *pixel;

        *pixel = match alpha {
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
    use super::{
        lay_over_linear_premultiplied, premultiply_from_srgb_premultiplied, premultiply_straight,
    };

    #[test]
    fn srgb_premultiplied_and_straight_agree_on_the_same_translucent_colour() {
        let mut from_straight = [180, 120, 60, 126];
        let mut from_colr = [89, 59, 29, 126];

        premultiply_straight(&mut from_straight);
        premultiply_from_srgb_premultiplied(&mut from_colr);

        for channel in 0..4 {
            assert!(
                from_straight[channel].abs_diff(from_colr[channel]) <= 1,
                "{from_straight:?} vs {from_colr:?}"
            );
        }
    }

    #[test]
    fn laying_linear_premultiplied_pixels_over_each_other_blends_in_linear_light() {
        let mut under = [255, 255, 255, 255];

        lay_over_linear_premultiplied(&mut under, [188, 188, 188, 128]);

        assert_eq!(under, [255, 255, 255, 255]);

        let mut black = [0, 0, 0, 255];

        lay_over_linear_premultiplied(&mut black, [188, 188, 188, 128]);

        assert_eq!(black, [188, 188, 188, 255]);
    }
}
