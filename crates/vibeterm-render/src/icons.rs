use std::f32::consts::TAU;

use vibeterm_ui::Icon;

const SAMPLES: u32 = 4;
const STROKE: f32 = 0.085;

type Line = &'static [(f32, f32)];

pub fn drawn(icon: Icon, side: u32) -> Vec<u8> {
    let arc = match icon {
        Icon::Arc { from, length } => Some((from, length)),
        _ => None,
    };
    let (lines, half) = strokes_of(icon, side);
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

                    is_on(x, y, &lines, half)
                        || is_in(x, y, dots)
                        || arc.is_some_and(|(from, length)| is_on_an_arc(x, y, from, length))
                })
                .count() as u32;

            pixels.push((hits * 255 / (SAMPLES * SAMPLES)) as u8);
        }
    }

    pixels
}

fn strokes_of(icon: Icon, side: u32) -> (Vec<Vec<(f32, f32)>>, f32) {
    let lines = lines_of(icon);
    let side = side as f32;

    if !matches!(icon, Icon::Minimize | Icon::Maximize | Icon::Restore) {
        let half = (STROKE / 2.0).max(0.5 / side);

        return (lines.iter().map(|line| line.to_vec()).collect(), half);
    }

    let half = (STROKE * side).round().max(1.0) / 2.0;
    let on_whole_pixels = |at: f32| ((at * side - half).round() + half) / side;
    let fitted = lines
        .iter()
        .map(|line| {
            line.iter()
                .map(|(x, y)| (on_whole_pixels(*x), on_whole_pixels(*y)))
                .collect()
        })
        .collect();

    (fitted, half / side)
}

fn is_on(x: f32, y: f32, lines: &[Vec<(f32, f32)>], half: f32) -> bool {
    lines.iter().any(|line| {
        line.windows(2)
            .any(|ends| distance((x, y), ends[0], ends[1]) <= half)
    })
}

fn is_on_an_arc(x: f32, y: f32, from: u8, length: u8) -> bool {
    const RADIUS: f32 = 0.345;
    const HALF: f32 = 0.07;

    if length == 0 {
        return false;
    }

    let turn_of = |parts: u8| f32::from(parts) / f32::from(Icon::PARTS_OF_A_RING) * TAU;
    let at = |turn: f32| (0.5 + RADIUS * turn.sin(), 0.5 - RADIUS * turn.cos());
    let is_at_an_end = |turn: f32| {
        let (end_x, end_y) = at(turn);

        (x - end_x).hypot(y - end_y) <= HALF
    };

    let begins = turn_of(from);
    let along = ((x - 0.5).atan2(0.5 - y) - begins).rem_euclid(TAU);
    let is_beside = ((x - 0.5).hypot(y - 0.5) - RADIUS).abs() <= HALF;

    is_beside && along <= turn_of(length)
        || is_at_an_end(begins)
        || is_at_an_end(begins + turn_of(length))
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
        Icon::Minimize => &[&[(0.2, 0.5), (0.8, 0.5)]],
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
        Icon::Paste => &[
            &[
                (0.2, 0.22),
                (0.8, 0.22),
                (0.8, 0.86),
                (0.2, 0.86),
                (0.2, 0.22),
            ],
            &[
                (0.38, 0.14),
                (0.62, 0.14),
                (0.62, 0.3),
                (0.38, 0.3),
                (0.38, 0.14),
            ],
        ],
        Icon::Open => &[
            &[
                (0.48, 0.2),
                (0.18, 0.2),
                (0.18, 0.82),
                (0.8, 0.82),
                (0.8, 0.52),
            ],
            &[(0.46, 0.54), (0.84, 0.16)],
            &[(0.6, 0.16), (0.84, 0.16), (0.84, 0.4)],
        ],
        Icon::Folder => &[&[
            (0.12, 0.22),
            (0.4, 0.22),
            (0.49, 0.34),
            (0.88, 0.34),
            (0.88, 0.8),
            (0.12, 0.8),
            (0.12, 0.22),
        ]],
        Icon::SplitRight => &[
            &[
                (0.14, 0.2),
                (0.86, 0.2),
                (0.86, 0.8),
                (0.14, 0.8),
                (0.14, 0.2),
            ],
            &[(0.5, 0.2), (0.5, 0.8)],
        ],
        Icon::SplitDown => &[
            &[
                (0.14, 0.2),
                (0.86, 0.2),
                (0.86, 0.8),
                (0.14, 0.8),
                (0.14, 0.2),
            ],
            &[(0.14, 0.5), (0.86, 0.5)],
        ],
        Icon::Globe => &[
            &[
                (0.870, 0.500),
                (0.842, 0.642),
                (0.762, 0.762),
                (0.642, 0.842),
                (0.500, 0.870),
                (0.358, 0.842),
                (0.238, 0.762),
                (0.158, 0.642),
                (0.130, 0.500),
                (0.158, 0.358),
                (0.238, 0.238),
                (0.358, 0.158),
                (0.500, 0.130),
                (0.642, 0.158),
                (0.762, 0.238),
                (0.842, 0.358),
                (0.870, 0.500),
            ],
            &[
                (0.660, 0.500),
                (0.639, 0.685),
                (0.580, 0.820),
                (0.500, 0.870),
                (0.420, 0.820),
                (0.361, 0.685),
                (0.340, 0.500),
                (0.361, 0.315),
                (0.420, 0.180),
                (0.500, 0.130),
                (0.580, 0.180),
                (0.639, 0.315),
                (0.660, 0.500),
            ],
            &[(0.13, 0.5), (0.87, 0.5)],
        ],
        Icon::Pencil => &[&[
            (0.17, 0.83),
            (0.22, 0.62),
            (0.68, 0.16),
            (0.84, 0.32),
            (0.38, 0.78),
            (0.17, 0.83),
        ]],
        Icon::Trash => &[
            &[(0.16, 0.28), (0.84, 0.28)],
            &[(0.27, 0.28), (0.31, 0.86), (0.69, 0.86), (0.73, 0.28)],
            &[(0.4, 0.28), (0.4, 0.15), (0.6, 0.15), (0.6, 0.28)],
        ],
        Icon::Pointer => &[&[
            (0.24, 0.12),
            (0.24, 0.8),
            (0.42, 0.64),
            (0.54, 0.88),
            (0.66, 0.82),
            (0.55, 0.59),
            (0.78, 0.57),
            (0.24, 0.12),
        ]],
        Icon::Scroll => &[
            &[(0.3, 0.32), (0.5, 0.13), (0.7, 0.32)],
            &[(0.3, 0.68), (0.5, 0.87), (0.7, 0.68)],
            &[(0.5, 0.13), (0.5, 0.87)],
        ],
        Icon::Arc { .. } => &[],
        Icon::Fetch => &[
            &[(0.5, 0.13), (0.5, 0.63)],
            &[(0.29, 0.43), (0.5, 0.64), (0.71, 0.43)],
            &[(0.17, 0.66), (0.17, 0.85), (0.83, 0.85), (0.83, 0.66)],
        ],
        Icon::Restart => &[
            &[
                (0.8, 0.36),
                (0.68, 0.22),
                (0.5, 0.17),
                (0.32, 0.22),
                (0.2, 0.36),
                (0.17, 0.52),
                (0.22, 0.69),
                (0.35, 0.81),
                (0.5, 0.85),
                (0.67, 0.8),
                (0.79, 0.67),
            ],
            &[(0.83, 0.14), (0.81, 0.37), (0.58, 0.36)],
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
    fn the_signs_of_the_window_are_sharp_and_in_the_middle_of_their_buttons() {
        for side in [12, 14, 17, 21, 28, 42] {
            let half = side as usize / 2;
            let whole = side as usize;

            let least_and_most = |icon: Icon| {
                let pixels = drawn(icon, side);
                let through_the_middle: Vec<u8> =
                    (0..whole).map(|row| pixels[row * whole + half]).collect();

                assert!(
                    through_the_middle
                        .iter()
                        .all(|covered| matches!(covered, 0 | 255)),
                    "{icon:?} {side} {through_the_middle:?}"
                );

                let first = through_the_middle.iter().position(|covered| *covered > 0);
                let last = through_the_middle.iter().rposition(|covered| *covered > 0);

                (first.unwrap(), last.unwrap())
            };

            for icon in [Icon::Minimize, Icon::Maximize, Icon::Restore] {
                let (first, last) = least_and_most(icon);

                assert!((first + last).abs_diff(whole - 1) <= 1, "{icon:?} {side}");
            }
        }
    }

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
            Icon::Paste,
            Icon::Open,
            Icon::Folder,
            Icon::SplitRight,
            Icon::SplitDown,
            Icon::Globe,
            Icon::Pencil,
            Icon::Trash,
            Icon::Pointer,
            Icon::Scroll,
            Icon::Restart,
            Icon::Fetch,
            Icon::RING,
            Icon::share_of_a_ring(25),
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
