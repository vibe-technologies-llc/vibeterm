use std::{
    env, fs,
    num::{NonZeroU16, NonZeroU32},
    path::Path,
    time::{Duration, Instant},
};

use vibeterm_core::{CellSize, GridSize};
use vibeterm_vt::{Colours, CursorShape, Settings, Terminal};

const LENGTH: usize = 16 << 20;
const PIECE: usize = 1 << 15;
const LASTS: Duration = Duration::from_secs(1);
const SIZE: GridSize = GridSize {
    columns: NonZeroU16::new(120).unwrap(),
    rows: NonZeroU16::new(36).unwrap(),
};
const CELL: CellSize = CellSize {
    width: NonZeroU32::new(10).unwrap(),
    height: NonZeroU32::new(20).unwrap(),
};

pub fn main() {
    let recorded = fs::read("tests/recorded/claude-code.bytes").expect("a recorded session");
    let source = fs::read_to_string("src/terminal/control.rs")
        .expect("a source file")
        .replace('\n', "\r\n")
        .into_bytes();
    let coloured: Vec<u8> = (0..=255)
        .flat_map(|index| {
            format!("\x1b[38;5;{index}mword \x1b[1;4mmore\x1b[0m é漢\r\n").into_bytes()
        })
        .collect();

    let scripts = "héllo wörld 你好 世界 → λx Ж ñandú 🚀 日本語 │ ✓\r\n"
        .repeat(64)
        .into_bytes();

    let said: Vec<String> = env::args()
        .skip(1)
        .filter(|said| !said.starts_with("--"))
        .collect();
    let files = said.iter().filter(|said| Path::new(said).is_file());

    for file in files.clone() {
        let sample = fs::read(file).expect("a file that can be read");

        println!("{file}: {:.0} MB a second", speed_over(&sample));
    }

    if files.count() > 0 {
        return;
    }

    let wanted = said.first();

    for (name, sample) in [
        ("a harness", recorded),
        ("source code", source),
        ("colours", coloured),
        ("other scripts", scripts),
    ]
    .into_iter()
    .filter(|(name, _)| wanted.is_none_or(|wanted| name.contains(wanted.as_str())))
    {
        println!("{name}: {:.0} MB a second", speed_over(&sample));
    }
}

fn speed_over(sample: &[u8]) -> f64 {
    let bytes: Vec<u8> = sample.iter().copied().cycle().take(LENGTH).collect();
    let begun = Instant::now();
    let mut fastest = Duration::MAX;

    while begun.elapsed() < LASTS {
        let mut terminal = Terminal::new(
            Settings {
                size: SIZE,
                cell: CELL,
                scrollback_lines: 10_000,
                cursor: CursorShape::Block,
                cursor_blinks: false,
            },
            Colours::default(),
        );

        let round_begun = Instant::now();

        for piece in bytes.chunks(PIECE) {
            let mut left = piece;

            while !left.is_empty() {
                left = &left[terminal.read(left).length..];
            }

            terminal.take_replies();
            terminal.take_events();
        }

        fastest = fastest.min(round_begun.elapsed());
    }

    bytes.len() as f64 / fastest.as_secs_f64() / 1e6
}
