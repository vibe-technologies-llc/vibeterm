use vibeterm_ui::Icon;

const SAMPLES: u32 = 4;
const STROKE: f32 = 0.085;

type Line = &'static [(f32, f32)];

pub fn drawn(icon: Icon, side: u32) -> Vec<u8> {
    let half = (STROKE / 2.0).max(0.5 / side as f32);
    let lines = lines_of(icon);
    let dots = dots_of(icon);
    let mut pixels = Vec::with_capacity((side * side) as usize);

    for row in 0..side {
        for column in 0..side {
            let hits = (0..SAMPLES * SAMPLES)
                .filter(|sample| {
                    let across = (sample % SAMPLES) as f32 + 0.5;
                    let down = (sample / SAMPLES) as f32 + 0.5;
                    let x = (column as f32 + across / SAMPLES as f32) / side as f32;
                    let y = (row as f32 + down / SAMPLES as f32) / side as f32;

                    is_on(x, y, lines, half) || is_in(x, y, dots)
                })
                .count() as u32;

            pixels.push((hits * 255 / (SAMPLES * SAMPLES)) as u8);
        }
    }

    pixels
}

fn is_on(x: f32, y: f32, lines: &[Line], half: f32) -> bool {
    lines.iter().any(|line| {
        line.windows(2)
            .any(|ends| distance((x, y), ends[0], ends[1]) <= half)
    })
}

fn is_in(x: f32, y: f32, dots: &[(f32, f32, f32)]) -> bool {
    dots.iter()
        .any(|(center_x, center_y, radius)| (x - center_x).hypot(y - center_y) <= *radius)
}

fn distance(point: (f32, f32), from: (f32, f32), to: (f32, f32)) -> f32 {
    let along = (to.0 - from.0, to.1 - from.1);
    let length = along.0 * along.0 + along.1 * along.1;

    let share = if length > 0.0 {
        (((point.0 - from.0) * along.0 + (point.1 - from.1) * along.1) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };

    (point.0 - from.0 - share * along.0).hypot(point.1 - from.1 - share * along.1)
}

const fn lines_of(icon: Icon) -> &'static [Line] {
    match icon {
        Icon::Close => &[&[(0.2, 0.2), (0.8, 0.8)], &[(0.8, 0.2), (0.2, 0.8)]],
        Icon::Plus => &[&[(0.5, 0.14), (0.5, 0.86)], &[(0.14, 0.5), (0.86, 0.5)]],
        Icon::Minus => &[&[(0.14, 0.5), (0.86, 0.5)]],
        Icon::Minimize => &[&[(0.18, 0.72), (0.82, 0.72)]],
        Icon::Maximize => &[&[(0.2, 0.2), (0.8, 0.2), (0.8, 0.8), (0.2, 0.8), (0.2, 0.2)]],
        Icon::Restore => &[
            &[
                (0.16, 0.36),
                (0.64, 0.36),
                (0.64, 0.84),
                (0.16, 0.84),
                (0.16, 0.36),
            ],
            &[
                (0.36, 0.36),
                (0.36, 0.16),
                (0.84, 0.16),
                (0.84, 0.64),
                (0.64, 0.64),
            ],
        ],
        Icon::Settings => &[
            &[(0.12, 0.26), (0.88, 0.26)],
            &[(0.12, 0.5), (0.88, 0.5)],
            &[(0.12, 0.74), (0.88, 0.74)],
        ],
        Icon::Search => &[
            &[
                (0.7, 0.42),
                (0.662, 0.56),
                (0.56, 0.662),
                (0.42, 0.7),
                (0.28, 0.662),
                (0.178, 0.56),
                (0.14, 0.42),
                (0.178, 0.28),
                (0.28, 0.178),
                (0.42, 0.14),
                (0.56, 0.178),
                (0.662, 0.28),
                (0.7, 0.42),
            ],
            &[(0.62, 0.62), (0.86, 0.86)],
        ],
        Icon::Up => &[&[(0.2, 0.64), (0.5, 0.34), (0.8, 0.64)]],
        Icon::Down => &[&[(0.2, 0.36), (0.5, 0.66), (0.8, 0.36)]],
        Icon::Check => &[&[(0.16, 0.54), (0.4, 0.78), (0.86, 0.26)]],
        Icon::Undo => &[
            &[(0.36, 0.16), (0.16, 0.36), (0.36, 0.56)],
            &[
                (0.16, 0.36),
                (0.6, 0.36),
                (0.74, 0.42),
                (0.83, 0.52),
                (0.84, 0.62),
                (0.78, 0.74),
                (0.6, 0.82),
                (0.4, 0.82),
            ],
        ],
        Icon::Copy => &[
            &[
                (0.34, 0.34),
                (0.84, 0.34),
                (0.84, 0.84),
                (0.34, 0.84),
                (0.34, 0.34),
            ],
            &[
                (0.2, 0.66),
                (0.16, 0.66),
                (0.16, 0.16),
                (0.66, 0.16),
                (0.66, 0.2),
            ],
        ],
        Icon::Left => &[&[(0.64, 0.2), (0.34, 0.5), (0.64, 0.8)]],
        Icon::Look => &[
            &[
                (0.82, 0.5),
                (0.777, 0.66),
                (0.66, 0.777),
                (0.5, 0.82),
                (0.34, 0.777),
                (0.223, 0.66),
                (0.18, 0.5),
                (0.223, 0.34),
                (0.34, 0.223),
                (0.5, 0.18),
                (0.66, 0.223),
                (0.777, 0.34),
                (0.82, 0.5),
            ],
            &[(0.5, 0.18), (0.5, 0.82)],
            &[(0.5, 0.34), (0.74, 0.34)],
            &[(0.5, 0.5), (0.8, 0.5)],
            &[(0.5, 0.66), (0.74, 0.66)],
        ],
        Icon::Font => &[
            &[(0.18, 0.82), (0.5, 0.16), (0.82, 0.82)],
            &[(0.3, 0.6), (0.7, 0.6)],
        ],
        Icon::Cursor => &[
            &[(0.36, 0.16), (0.64, 0.16)],
            &[(0.36, 0.84), (0.64, 0.84)],
            &[(0.5, 0.16), (0.5, 0.84)],
        ],
        Icon::Window => &[
            &[
                (0.14, 0.2),
                (0.86, 0.2),
                (0.86, 0.8),
                (0.14, 0.8),
                (0.14, 0.2),
            ],
            &[(0.14, 0.4), (0.86, 0.4)],
        ],
        Icon::Terminal => &[
            &[(0.18, 0.24), (0.44, 0.5), (0.18, 0.76)],
            &[(0.52, 0.76), (0.84, 0.76)],
        ],
        Icon::Keys => &[
            &[
                (0.1, 0.26),
                (0.9, 0.26),
                (0.9, 0.74),
                (0.1, 0.74),
                (0.1, 0.26),
            ],
            &[(0.34, 0.61), (0.66, 0.61)],
        ],
        Icon::Called => &[&[(0.5, 0.18), (0.5, 0.58)]],
        Icon::NotEqual => &[
            &[(0.12, 0.38), (0.88, 0.38)],
            &[(0.12, 0.64), (0.88, 0.64)],
            &[(0.68, 0.16), (0.32, 0.86)],
        ],
        Icon::Arrow => &[
            &[(0.1, 0.5), (0.9, 0.5)],
            &[(0.64, 0.26), (0.9, 0.5), (0.64, 0.74)],
        ],
        Icon::Lock => &[
            &[
                (0.2, 0.46),
                (0.8, 0.46),
                (0.8, 0.86),
                (0.2, 0.86),
                (0.2, 0.46),
            ],
            &[
                (0.32, 0.46),
                (0.32, 0.31),
                (0.37, 0.19),
                (0.5, 0.14),
                (0.63, 0.19),
                (0.68, 0.31),
                (0.68, 0.46),
            ],
        ],
        Icon::Together => &[
            &[
                (0.34, 0.34),
                (0.28, 0.42),
                (0.26, 0.5),
                (0.28, 0.58),
                (0.34, 0.66),
            ],
            &[
                (0.66, 0.34),
                (0.72, 0.42),
                (0.74, 0.5),
                (0.72, 0.58),
                (0.66, 0.66),
            ],
            &[
                (0.22, 0.22),
                (0.14, 0.35),
                (0.12, 0.5),
                (0.14, 0.65),
                (0.22, 0.78),
            ],
            &[
                (0.78, 0.22),
                (0.86, 0.35),
                (0.88, 0.5),
                (0.86, 0.65),
                (0.78, 0.78),
            ],
        ],
    }
}

const fn dots_of(icon: Icon) -> &'static [(f32, f32, f32)] {
    match icon {
        Icon::Settings => &[(0.34, 0.26, 0.11), (0.66, 0.5, 0.11), (0.4, 0.74, 0.11)],
        Icon::Keys => &[
            (0.27, 0.42, 0.045),
            (0.42, 0.42, 0.045),
            (0.58, 0.42, 0.045),
            (0.73, 0.42, 0.045),
        ],
        Icon::Called => &[(0.5, 0.78, 0.07)],
        Icon::Together => &[(0.5, 0.5, 0.085)],
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_ui::Icon;

    use super::drawn;

    #[test]
    fn every_icon_is_seen_at_the_smallest_size_and_leaves_its_edge_clear() {
        for icon in [
            Icon::Close,
            Icon::Plus,
            Icon::Minus,
            Icon::Minimize,
            Icon::Maximize,
            Icon::Restore,
            Icon::Settings,
            Icon::Search,
            Icon::Up,
            Icon::Down,
            Icon::Check,
            Icon::Undo,
            Icon::Copy,
            Icon::Left,
            Icon::Look,
            Icon::Font,
            Icon::Cursor,
            Icon::Window,
            Icon::Terminal,
            Icon::Keys,
            Icon::Called,
            Icon::NotEqual,
            Icon::Arrow,
            Icon::Lock,
            Icon::Together,
        ] {
            for side in [12, 14, 56] {
                let pixels = drawn(icon, side);
                let side = side as usize;

                assert_eq!(pixels.len(), side * side);
                assert!(pixels.iter().any(|pixel| *pixel > 110), "{icon:?} {side}");
                assert!(pixels[..side].iter().all(|pixel| *pixel == 0), "{icon:?}");
            }
        }
    }
}
