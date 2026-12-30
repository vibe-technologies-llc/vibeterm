#![no_main]

use std::num::{NonZeroU16, NonZeroU32};

use libfuzzer_sys::fuzz_target;
use vibeterm_core::{CellSize, GridSize};
use vibeterm_vt::{By, Colours, CursorShape, Edge, Point, Scroll, Settings, Step, Terminal, View};

const USED: u8 = 0xff;
const CELL: CellSize = CellSize {
    width: NonZeroU32::new(10).unwrap(),
    height: NonZeroU32::new(20).unwrap(),
};
const WAYS: [By; 4] = [By::Letter, By::Word, By::Line, By::Block];
const STEPS: [Step; 16] = [
    Step::Left,
    Step::Right,
    Step::Up,
    Step::Down,
    Step::WordLeft,
    Step::WordRight,
    Step::LineStart,
    Step::LineEnd,
    Step::HalfAPageUp,
    Step::HalfAPageDown,
    Step::PageUp,
    Step::PageDown,
    Step::Top,
    Step::Bottom,
    Step::PromptBefore,
    Step::PromptAfter,
];

fn sized(columns: u8, rows: u8) -> GridSize {
    GridSize {
        columns: NonZeroU16::MIN.saturating_add(u16::from(columns % 80)),
        rows: NonZeroU16::MIN.saturating_add(u16::from(rows % 30)),
    }
}

fn read_whole(terminal: &mut Terminal, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        let read = terminal.read(bytes);

        assert!(read.length > 0 || read.job.is_some(), "nothing was read");

        bytes = &bytes[read.length..];

        if let Some(job) = read.job {
            let done = if job.names_a_file() {
                job.refused_from_elsewhere()
            } else {
                job.done()
            };

            terminal.take_picture(done);
        }
    }
}

fn use_it(terminal: &mut Terminal, view: &mut View, [way, one, two]: [u8; 3]) {
    let column = u16::from(two) % terminal.size().columns;
    let line = u64::from(one);

    let point = Point {
        line,
        column,
        is_past_the_middle: way & 0x80 != 0,
    };

    match way % 14 {
        0 => terminal.resize(sized(one, two), CELL),
        1 => terminal.scroll(Scroll::Up(usize::from(one))),
        2 => terminal.scroll(Scroll::ToTheBottom),
        3 => terminal.select(WAYS[usize::from(way >> 4) % WAYS.len()], point),
        4 => terminal.select_to(point),

        5 => {
            terminal.search("a");
            terminal.next_match(one & 1 == 0);
        }

        6 => terminal.keep_lines(usize::from(one)),
        7 => terminal.begin_marking(),
        8 => terminal.pick(WAYS[usize::from(one) % WAYS.len()]),
        9 => terminal.step_the_marker(STEPS[usize::from(one) % STEPS.len()], two & 1 == 0),
        10 => terminal.go_to_the_other_end(),
        11 => terminal.stop_searching(),

        12 => {
            terminal.reach(Edge { line, column });
        }

        _ => {
            terminal.everything_found();
        }
    }

    let link = terminal.link_at(line, column);

    terminal.paths_at(line, column);
    terminal.selected_text();
    terminal.look(view, link.as_ref());
}

fuzz_target!(|data: &[u8]| {
    let mut terminal = Terminal::new(
        Settings {
            size: sized(19, 5),
            cell: CELL,
            scrollback_lines: 100,
            cursor: CursorShape::Block,
            cursor_blinks: false,
        },
        Colours::default(),
    );

    let mut view = View::new(terminal.size(), CELL);
    let mut left = data;

    while !left.is_empty() {
        let end = left
            .iter()
            .position(|byte| *byte == USED)
            .unwrap_or(left.len());
        let (written, rest) = left.split_at(end);

        read_whole(&mut terminal, written);

        left = match rest {
            [USED, USED, rest @ ..] => {
                read_whole(&mut terminal, &[USED]);
                rest
            }

            [USED, way, one, two, rest @ ..] => {
                use_it(&mut terminal, &mut view, [*way, *one, *two]);
                rest
            }

            _ => &[],
        };

        assert!(terminal.size().holds(terminal.cursor()), "the cursor left");
    }

    terminal.look(&mut view, None);
    terminal.take_events();
    terminal.take_replies();
});
