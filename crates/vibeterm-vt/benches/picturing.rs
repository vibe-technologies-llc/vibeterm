use std::{
    env, fs,
    num::{NonZeroU16, NonZeroU32},
    time::{Duration, Instant},
};

use vibeterm_core::{CellSize, GridSize};
use vibeterm_vt::{Colours, CursorShape, Settings, Terminal};

const LASTS: Duration = Duration::from_millis(500);
const SENT: [&str; 4] = ["png", "rgb", "jpeg", "sixel"];
const SIZE: GridSize = GridSize {
    columns: NonZeroU16::new(120).unwrap(),
    rows: NonZeroU16::new(36).unwrap(),
};
const CELL: CellSize = CellSize {
    width: NonZeroU32::new(10).unwrap(),
    height: NonZeroU32::new(20).unwrap(),
};

pub fn main() {
    let wanted = env::args().skip(1).find(|said| !said.starts_with("--"));

    for name in SENT.into_iter().filter(|name| {
        wanted
            .as_ref()
            .is_none_or(|wanted| name.contains(wanted.as_str()))
    }) {
        let sent = fs::read(format!("benches/sent/{name}.bytes")).expect("a picture as it is sent");

        println!("{name}: {:.2} ms a picture", time_of(&sent));
    }
}

fn time_of(sent: &[u8]) -> f64 {
    let begun = Instant::now();
    let mut fastest = Duration::MAX;

    while begun.elapsed() < LASTS {
        let mut terminal = Terminal::new(
            Settings {
                size: SIZE,
                cell: CELL,
                scrollback_lines: 0,
                cursor: CursorShape::Block,
                cursor_blinks: false,
            },
            Colours::default(),
        );

        let round_begun = Instant::now();

        let pixels = pixels_shown(&mut terminal, sent);

        fastest = fastest.min(round_begun.elapsed());

        assert!(pixels > 0, "no picture came of what was sent");
    }

    fastest.as_secs_f64() * 1e3
}

fn pixels_shown(terminal: &mut Terminal, sent: &[u8]) -> usize {
    let mut left = sent;
    let mut pixels = 0;

    while !left.is_empty() {
        let read = terminal.read(left);

        left = &left[read.length..];

        if let Some(job) = read.job {
            let done = job.done();

            if let Ok(picture) = &done.picture {
                pixels += picture.rgba().len() / 4;
            }

            terminal.take_picture(done);
        }
    }

    pixels
}
