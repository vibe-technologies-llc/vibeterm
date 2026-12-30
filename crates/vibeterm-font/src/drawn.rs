use crate::typesetter::{Glyph, Ink, Metrics};

const ARMS: &[u8; 4 * 0x80] = b"\
0101020210102020010102021010202001010202101020200110021001200220\
0011001200210022110012002100220010011002200120021110121021101120\
2120221012202220101110122011102120212012102220220111011202110212\
0121012202210222110111021201120221012102220122021111111212111212\
2111112121212112221111221221221212222122222122220101020210102020\
0303303003100130033000130031003313003100330010033001300313103130\
3330101330313033031301310333130331013303131331313333000000000000\
0000000000000000000110000100001000022000020000200201102001022010";
const LIGHT: u8 = b'1';
const HEAVY: u8 = b'2';
const DOUBLE: u8 = b'3';
const FULL: u8 = u8::MAX;
const SAMPLES: u32 = 4;

struct Canvas {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

pub fn draws(letter: char) -> bool {
    matches!(
        letter,
        '\u{2500}'..='\u{259f}'
            | '\u{2800}'..='\u{28ff}'
            | '\u{e0b0}'..='\u{e0bf}'
            | '\u{ee00}'..='\u{ee05}'
            | '\u{1fb00}'..='\u{1fb3b}'
    )
}

pub fn drawn(letter: char, metrics: Metrics) -> Option<Glyph> {
    let mut canvas = Canvas::blank(metrics);
    let code = u32::from(letter);
    let line = metrics.line.max(metrics.cell.width.get() / 8).max(1);

    match letter {
        '\u{2504}'..='\u{250b}' | '\u{254c}'..='\u{254f}' => dashes(&mut canvas, code, line),
        '\u{256d}'..='\u{2570}' => arc(&mut canvas, code, line),
        '\u{2571}'..='\u{2573}' => diagonals(&mut canvas, code, line),
        '\u{2500}'..='\u{257f}' => arms(&mut canvas, code, line),
        '\u{2580}'..='\u{259f}' => blocks(&mut canvas, code),
        '\u{2800}'..='\u{28ff}' => braille(&mut canvas, code),
        '\u{e0b0}'..='\u{e0bf}' => separators(&mut canvas, code, line),
        '\u{ee00}'..='\u{ee05}' => progress(&mut canvas, code, metrics, line),
        '\u{1fb00}'..='\u{1fb3b}' => sextants(&mut canvas, code),
        _ => return None,
    }

    canvas
        .pixels
        .iter()
        .any(|pixel| *pixel > 0)
        .then_some(Glyph {
            ink: Ink::Coverage,
            left: 0,
            top: 0,
            width: canvas.width,
            height: canvas.height,
            pixels: canvas.pixels,
        })
}

impl Canvas {
    fn blank(metrics: Metrics) -> Self {
        let width = metrics.cell.width.get();
        let height = metrics.cell.height.get();

        Self {
            width,
            height,
            pixels: vec![0; (width * height) as usize],
        }
    }

    fn fill(&mut self, left: i32, top: i32, right: i32, bottom: i32, with: u8) {
        let across =
            left.clamp(0, self.width as i32) as usize..right.clamp(0, self.width as i32) as usize;
        let down =
            top.clamp(0, self.height as i32) as usize..bottom.clamp(0, self.height as i32) as usize;

        if across.is_empty() {
            return;
        }

        for row in down {
            let start = row * self.width as usize;

            self.pixels[start + across.start..start + across.end].fill(with);
        }
    }

    fn fill_parts(&mut self, across: (u32, u32, u32), down: (u32, u32, u32)) {
        let place =
            |part: u32, of: u32, length: u32| ((part * length) as f32 / of as f32).round() as i32;

        self.fill(
            place(across.0, across.2, self.width),
            place(down.0, down.2, self.height),
            place(across.1, across.2, self.width),
            place(down.1, down.2, self.height),
            FULL,
        );
    }

    fn fill_where(&mut self, is_within: impl Fn(f32, f32) -> bool) {
        for row in 0..self.height {
            for column in 0..self.width {
                let mut hits = 0;

                for sample in 0..SAMPLES * SAMPLES {
                    let across = (sample % SAMPLES) as f32 + 0.5;
                    let down = (sample / SAMPLES) as f32 + 0.5;
                    let x = column as f32 + across / SAMPLES as f32;
                    let y = row as f32 + down / SAMPLES as f32;

                    hits += u32::from(is_within(x, y));
                }

                let place = (row * self.width + column) as usize;
                let covered = (hits * u32::from(FULL) / (SAMPLES * SAMPLES)) as u8;

                self.pixels[place] = self.pixels[place].max(covered);
            }
        }
    }
}

fn arms(canvas: &mut Canvas, code: u32, line: u32) {
    let start = 4 * (code - 0x2500) as usize;
    let [up, right, down, left] = [0, 1, 2, 3].map(|arm| ARMS[start + arm]);

    let line = line as i32;
    let width = canvas.width as i32;
    let height = canvas.height as i32;

    let x = (width - line) / 2;
    let y = (height - line) / 2;

    let outer = |arm: u8| match arm {
        HEAVY => (line / 2 + line % 2, line / 2 + line % 2),
        DOUBLE => (line, line),
        _ => (0, 0),
    };
    let widest = |one: u8, other: u8| outer(one).0.max(outer(other).0);
    let over_y = widest(left, right);
    let over_x = widest(up, down);

    if up >= LIGHT {
        let (before, after) = outer(up);

        canvas.fill(x - before, 0, x + line + after, y + line + over_y, FULL);
    }

    if down >= LIGHT {
        let (before, after) = outer(down);

        canvas.fill(x - before, y - over_y, x + line + after, height, FULL);
    }

    if left >= LIGHT {
        let (before, after) = outer(left);

        canvas.fill(0, y - before, x + line + over_x, y + line + after, FULL);
    }

    if right >= LIGHT {
        let (before, after) = outer(right);

        canvas.fill(x - over_x, y - before, width, y + line + after, FULL);
    }

    let is_crossed_across = up == LIGHT && down == LIGHT;
    let is_crossed_down = left == LIGHT && right == LIGHT;
    let has_single_across = up == LIGHT || down == LIGHT;
    let has_single_down = left == LIGHT || right == LIGHT;
    let ends_early = |has_single: bool, is_crossed: bool, goes_on: bool| {
        if is_crossed || has_single && !goes_on {
            line
        } else {
            0
        }
    };

    if right == DOUBLE {
        let from = x + ends_early(has_single_across, is_crossed_across, left == DOUBLE);

        canvas.fill(from, y, width, y + line, 0);
    }

    if left == DOUBLE {
        let to = x + line - ends_early(has_single_across, is_crossed_across, right == DOUBLE);

        canvas.fill(0, y, to, y + line, 0);
    }

    if down == DOUBLE {
        let from = y + ends_early(has_single_down, is_crossed_down, up == DOUBLE);

        canvas.fill(x, from, x + line, height, 0);
    }

    if up == DOUBLE {
        let to = y + line - ends_early(has_single_down, is_crossed_down, down == DOUBLE);

        canvas.fill(x, 0, x + line, to, 0);
    }
}

fn dashes(canvas: &mut Canvas, code: u32, line: u32) {
    let (count, place) = match code {
        0x2504..=0x2507 => (3, code - 0x2504),
        0x2508..=0x250b => (4, code - 0x2508),
        _ => (2, code - 0x254c),
    };
    let is_heavy = place % 2 == 1;
    let is_upright = place >= 2;
    let thick = (line * if is_heavy { 2 } else { 1 }) as i32;
    let length = if is_upright {
        canvas.height
    } else {
        canvas.width
    } as i32;
    let across = if is_upright {
        canvas.width
    } else {
        canvas.height
    } as i32;

    let start = (across - thick) / 2;
    let gap = (length / (count * 4)).max(1);

    for dash in 0..count {
        let from = dash * length / count + gap / 2;
        let to = (dash + 1) * length / count - (gap - gap / 2);

        if is_upright {
            canvas.fill(start, from, start + thick, to, FULL);
        } else {
            canvas.fill(from, start, to, start + thick, FULL);
        }
    }
}

fn arc(canvas: &mut Canvas, code: u32, line: u32) {
    let line = line as i32;
    let width = canvas.width as f32;
    let height = canvas.height as f32;
    let half = line as f32 / 2.0;

    let x = ((canvas.width as i32 - line) / 2) as f32 + half;
    let y = ((canvas.height as i32 - line) / 2) as f32 + half;

    let radius = x.min(y).min(width - x).min(height - y);

    let (goes_right, goes_down) = match code {
        0x256d => (true, true),
        0x256e => (false, true),
        0x256f => (false, false),
        _ => (true, false),
    };

    canvas.fill_where(|at_x, at_y| {
        let across = if goes_right { at_x - x } else { x - at_x };
        let down = if goes_down { at_y - y } else { y - at_y };

        if across >= radius {
            down.abs() <= half
        } else if down >= radius {
            across.abs() <= half
        } else {
            ((across - radius).hypot(down - radius) - radius).abs() <= half
        }
    });
}

fn diagonals(canvas: &mut Canvas, code: u32, line: u32) {
    if code != 0x2572 {
        slash(canvas, true, line);
    }

    if code != 0x2571 {
        slash(canvas, false, line);
    }
}

fn slash(canvas: &mut Canvas, rises: bool, line: u32) {
    let width = canvas.width as f32;
    let height = canvas.height as f32;
    let half = line as f32 / 2.0;

    let length = width.hypot(height);

    canvas.fill_where(|x, y| {
        let y = if rises { height - y } else { y };

        (height * x - width * y).abs() / length <= half
    });
}

fn blocks(canvas: &mut Canvas, code: u32) {
    const UPPER_LEFT: u32 = 1;
    const UPPER_RIGHT: u32 = 1 << 1;
    const LOWER_LEFT: u32 = 1 << 2;
    const LOWER_RIGHT: u32 = 1 << 3;

    let whole = (0, 1, 1);

    match code {
        0x2580 => canvas.fill_parts(whole, (0, 1, 2)),
        0x2581..=0x2588 => canvas.fill_parts(whole, (0x2588 - code, 8, 8)),
        0x2589..=0x258f => canvas.fill_parts((0, 0x2590 - code, 8), whole),
        0x2590 => canvas.fill_parts((1, 2, 2), whole),

        0x2591..=0x2593 => {
            let shade = (code - 0x2590) * u32::from(FULL) / 4;

            canvas.pixels.fill(shade as u8);
        }

        0x2594 => canvas.fill_parts(whole, (0, 1, 8)),
        0x2595 => canvas.fill_parts((7, 8, 8), whole),

        _ => {
            let quarters = [
                LOWER_LEFT,
                LOWER_RIGHT,
                UPPER_LEFT,
                UPPER_LEFT | LOWER_LEFT | LOWER_RIGHT,
                UPPER_LEFT | LOWER_RIGHT,
                UPPER_LEFT | UPPER_RIGHT | LOWER_LEFT,
                UPPER_LEFT | UPPER_RIGHT | LOWER_RIGHT,
                UPPER_RIGHT,
                UPPER_RIGHT | LOWER_LEFT,
                UPPER_RIGHT | LOWER_LEFT | LOWER_RIGHT,
            ][(code - 0x2596) as usize];

            for quarter in 0..4 {
                if quarters & 1 << quarter != 0 {
                    let (across, down) = (quarter % 2, quarter / 2);

                    canvas.fill_parts((across, across + 1, 2), (down, down + 1, 2));
                }
            }
        }
    }
}

fn sextants(canvas: &mut Canvas, code: u32) {
    const LEFT_HALF: u32 = 0b1_0101;
    const RIGHT_HALF: u32 = 0b10_1010;

    let mut parts = code - 0x1fb00 + 1;

    if parts >= LEFT_HALF {
        parts += 1;
    }

    if parts >= RIGHT_HALF {
        parts += 1;
    }

    for part in 0..6 {
        if parts & 1 << part != 0 {
            let (across, down) = (part % 2, part / 2);

            canvas.fill_parts((across, across + 1, 2), (down, down + 1, 3));
        }
    }
}

fn braille(canvas: &mut Canvas, code: u32) {
    const PLACES: [(u32, u32); 8] = [
        (0, 0),
        (0, 1),
        (0, 2),
        (1, 0),
        (1, 1),
        (1, 2),
        (0, 3),
        (1, 3),
    ];

    let dots = code - 0x2800;
    let width = canvas.width as f32;
    let height = canvas.height as f32;

    let radius = (width / 2.0).min(height / 4.0) * 0.32;

    for (dot, (column, row)) in PLACES.into_iter().enumerate() {
        if dots & 1 << dot == 0 {
            continue;
        }

        let center_x = (column as f32 + 0.5) * width / 2.0;
        let center_y = (row as f32 + 0.5) * height / 4.0;

        canvas.fill_where(|x, y| (x - center_x).hypot(y - center_y) <= radius.max(0.6));
    }
}

fn separators(canvas: &mut Canvas, code: u32, line: u32) {
    let width = canvas.width as f32;
    let height = canvas.height as f32;
    let middle = height / 2.0;
    let half = line as f32 / 2.0;

    let slope = middle.hypot(width);

    let from_the_point =
        move |x: f32, y: f32| (width * (y - middle).abs() + middle * x - width * middle) / slope;
    let from_the_curve = move |x: f32, y: f32| {
        let across = x / width;
        let down = (y - middle) / middle;

        (across.hypot(down) - 1.0) * width.min(middle)
    };

    match code {
        0xe0b0 => canvas.fill_where(|x, y| from_the_point(x, y) <= 0.0),
        0xe0b1 => canvas.fill_where(|x, y| (from_the_point(x, y) + half).abs() <= half),
        0xe0b2 => canvas.fill_where(|x, y| from_the_point(width - x, y) <= 0.0),
        0xe0b3 => canvas.fill_where(|x, y| (from_the_point(width - x, y) + half).abs() <= half),
        0xe0b4 => canvas.fill_where(|x, y| from_the_curve(x, y) <= 0.0),
        0xe0b5 => canvas.fill_where(|x, y| (from_the_curve(x, y) + half).abs() <= half),
        0xe0b6 => canvas.fill_where(|x, y| from_the_curve(width - x, y) <= 0.0),
        0xe0b7 => canvas.fill_where(|x, y| (from_the_curve(width - x, y) + half).abs() <= half),
        0xe0b8 => canvas.fill_where(|x, y| height * x <= width * y),
        0xe0ba => canvas.fill_where(|x, y| height * (width - x) <= width * y),
        0xe0bc => canvas.fill_where(|x, y| height * x <= width * (height - y)),
        0xe0be => canvas.fill_where(|x, y| height * (width - x) <= width * (height - y)),
        0xe0b9 | 0xe0bf => slash(canvas, false, line),
        _ => slash(canvas, true, line),
    }
}

fn progress(canvas: &mut Canvas, code: u32, metrics: Metrics, line: u32) {
    let line = line as i32;
    let width = canvas.width as i32;
    let baseline = metrics.baseline as i32;

    let above = (baseline - metrics.capital as i32 - 2 * line).max(0);
    let below = (baseline + 2 * line).min(canvas.height as i32);
    let begins = matches!(code, 0xee00 | 0xee03);
    let ends = matches!(code, 0xee02 | 0xee05);
    let is_full = code >= 0xee03;

    let left = if begins { line } else { 0 };
    let right = if ends { width - line } else { width };

    canvas.fill(left, above, right, above + line, FULL);
    canvas.fill(left, below - line, right, below, FULL);

    if begins {
        canvas.fill(left, above, left + line, below, FULL);
    }

    if ends {
        canvas.fill(right - line, above, right, below, FULL);
    }

    if is_full {
        canvas.fill(
            if begins { left + 2 * line } else { 0 },
            above + 2 * line,
            if ends { right - 2 * line } else { width },
            below - 2 * line,
            FULL,
        );
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use vibeterm_core::CellSize;

    use super::{Metrics, drawn, draws};

    fn metrics(width: u32, height: u32) -> Metrics {
        Metrics {
            cell: CellSize {
                width: NonZeroU32::new(width).unwrap(),
                height: NonZeroU32::new(height).unwrap(),
            },
            aside: 0,
            baseline: height * 3 / 4,
            capital: height / 2,
            underline: height * 4 / 5,
            strike: height / 2,
            line: 1,
        }
    }

    fn picture(letter: char, width: u32, height: u32) -> Vec<String> {
        drawn(letter, metrics(width, height))
            .unwrap()
            .pixels
            .chunks(width as usize)
            .map(|row| {
                row.iter()
                    .map(|pixel| if *pixel > 127 { '#' } else { '.' })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn double_lines_meet_as_they_should() {
        assert_eq!(
            picture('╬', 7, 7),
            [
                "..#.#..", "..#.#..", "###.###", ".......", "###.###", "..#.#..", "..#.#.."
            ]
        );
        assert_eq!(
            picture('╔', 7, 7),
            [
                ".......", ".......", "..#####", "..#....", "..#.###", "..#.#..", "..#.#.."
            ]
        );
        assert_eq!(
            picture('╞', 7, 7),
            [
                "...#...", "...#...", "...####", "...#...", "...####", "...#...", "...#..."
            ]
        );
        assert_eq!(
            picture('╤', 7, 7),
            [
                ".......", ".......", "#######", ".......", "#######", "...#...", "...#..."
            ]
        );
        assert_eq!(
            picture('╪', 7, 7),
            [
                "...#...", "...#...", "#######", "...#...", "#######", "...#...", "...#..."
            ]
        );
    }

    #[test]
    fn lines_reach_the_edges_they_go_to_and_no_other() {
        for (letter, up, right, down, left) in [
            ('─', false, true, false, true),
            ('│', true, false, true, false),
            ('┌', false, true, true, false),
            ('╯', true, false, false, true),
            ('╭', false, true, true, false),
            ('╼', false, true, false, true),
            ('┫', true, false, true, true),
            ('╽', true, false, true, false),
        ] {
            let rows = picture(letter, 9, 19);
            let ends = |row: &String| (row.starts_with('#'), row.ends_with('#'));

            assert_eq!(rows[0].contains('#'), up, "{letter} up");
            assert_eq!(rows[18].contains('#'), down, "{letter} down");
            assert_eq!(rows.iter().any(|row| ends(row).0), left, "{letter} left");
            assert_eq!(rows.iter().any(|row| ends(row).1), right, "{letter} right");
        }
    }

    #[test]
    fn blocks_fill_their_part() {
        assert_eq!(picture('▀', 2, 4), ["##", "##", "..", ".."]);
        assert_eq!(picture('▂', 2, 4), ["..", "..", "..", "##"]);
        assert_eq!(picture('▌', 4, 1), ["##.."]);
        assert_eq!(picture('▞', 2, 2), [".#", "#."]);
        assert_eq!(picture('\u{1fb00}', 2, 3), ["#.", "..", ".."]);
        assert_eq!(picture('\u{1fb3b}', 2, 3), [".#", "##", "##"]);
        assert_eq!(picture('⣿', 2, 4).concat(), "########");
    }

    #[test]
    fn a_bar_of_progress_is_one_from_end_to_end() {
        let bar = |letters: &str| -> Vec<String> {
            let parts: Vec<Vec<String>> = letters
                .chars()
                .map(|letter| picture(letter, 6, 16))
                .collect();

            (0..16)
                .map(|row| parts.iter().map(|part| part[row].as_str()).collect())
                .filter(|row: &String| row.contains('#'))
                .collect()
        };

        assert_eq!(
            bar("\u{ee03}\u{ee04}\u{ee05}"),
            [
                ".################.",
                ".#..............#.",
                ".#.############.#.",
                ".#.############.#.",
                ".#.############.#.",
                ".#.############.#.",
                ".#.############.#.",
                ".#.############.#.",
                ".#.############.#.",
                ".#.############.#.",
                ".#..............#.",
                ".################.",
            ]
        );
        assert_eq!(bar("\u{ee03}\u{ee01}\u{ee02}")[5], ".#.###..........#.");
    }

    #[test]
    fn every_letter_that_is_drawn_draws_something_at_any_size() {
        let letters = ('\u{2500}'..='\u{28ff}')
            .chain('\u{e0b0}'..='\u{e0bf}')
            .chain('\u{ee00}'..='\u{ee05}')
            .chain('\u{1fb00}'..='\u{1fb3b}')
            .filter(|letter| draws(*letter) && *letter != '\u{2800}');

        for letter in letters {
            for (width, height) in [(1, 1), (5, 11), (9, 20), (31, 64)] {
                let glyph = drawn(letter, metrics(width, height));

                assert!(
                    glyph.is_some() || width == 1,
                    "{letter} at {width} by {height}"
                );
            }
        }
    }
}
