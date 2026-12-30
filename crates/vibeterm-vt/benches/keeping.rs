use std::{
    env, fs, hint,
    num::{NonZeroU16, NonZeroU32},
    time::{Duration, Instant},
};

use vibeterm_core::{CellSize, GridSize};
use vibeterm_vt::{
    Colours, Copying, CursorShape, Scroll, SearchOptions, Settings, Terminal, View, WhatToCopy,
};

const LINES: usize = 10_000;
const LASTS: Duration = Duration::from_millis(500);
const CELL: CellSize = CellSize {
    width: NonZeroU32::new(10).unwrap(),
    height: NonZeroU32::new(20).unwrap(),
};
const WIDE: GridSize = sized(120, 36);
const NARROW: GridSize = sized(70, 36);

type Work = fn(&mut Terminal);

const WORKS: [(&str, Work); 6] = [
    ("a width changed", |terminal| {
        terminal.resize(NARROW, CELL);
        terminal.resize(WIDE, CELL);
    }),
    ("a height changed", |terminal| {
        terminal.resize(sized(120, 30), CELL);
        terminal.resize(WIDE, CELL);
    }),
    ("a word sought", |terminal| {
        hint::black_box(terminal.search("terminal"));
    }),
    ("an expression sought", |terminal| {
        let options = SearchOptions {
            is_regex: true,
            ..SearchOptions::default()
        };

        hint::black_box(terminal.search_with(r"fn \w+_\w+\(", options));
    }),
    ("everything copied", |terminal| {
        let mut copying = Copying::new(WhatToCopy::Scrollback);

        while hint::black_box(terminal.copy_a_piece(&mut copying)).is_more {}
    }),
    ("a hundred pages looked at", |terminal| {
        let mut view = View::new(WIDE, CELL);

        for page in 0..100 {
            terminal.scroll(Scroll::To(page * 36));
            terminal.look(&mut view, None);
        }

        terminal.show_the_end();
    }),
];

const fn sized(columns: u16, rows: u16) -> GridSize {
    GridSize {
        columns: NonZeroU16::new(columns).unwrap(),
        rows: NonZeroU16::new(rows).unwrap(),
    }
}

pub fn main() {
    let wanted = env::args().skip(1).find(|said| !said.starts_with("--"));
    let source = fs::read_to_string("src/terminal/control.rs").expect("a source file");
    let coloured: String = source
        .lines()
        .cycle()
        .take(LINES + 36)
        .enumerate()
        .map(|(place, line)| match line.split_once(' ') {
            Some((first, rest)) if place % 2 == 0 => {
                format!("{first} \x1b[3{}m{rest}\x1b[m\r\n", place % 8)
            }

            _ => format!("{line}\r\n"),
        })
        .collect();

    let mut terminal = Terminal::new(
        Settings {
            size: WIDE,
            cell: CELL,
            scrollback_lines: LINES,
            cursor: CursorShape::Block,
            cursor_blinks: false,
        },
        Colours::default(),
    );
    let mut left = coloured.as_bytes();

    while !left.is_empty() {
        left = &left[terminal.read(left).length..];
    }

    for (name, work) in WORKS.into_iter().filter(|(name, _)| {
        wanted
            .as_ref()
            .is_none_or(|wanted| name.contains(wanted.as_str()))
    }) {
        println!("{name}: {:.2} ms", time_of(work, &mut terminal));
    }
}

fn time_of(work: Work, terminal: &mut Terminal) -> f64 {
    let begun = Instant::now();
    let mut fastest = Duration::MAX;

    while begun.elapsed() < LASTS {
        let round_begun = Instant::now();

        work(terminal);
        fastest = fastest.min(round_begun.elapsed());
    }

    fastest.as_secs_f64() * 1e3
}
