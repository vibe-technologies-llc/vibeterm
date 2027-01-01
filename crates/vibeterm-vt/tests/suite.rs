mod answers;
mod commands;
mod finding;
mod hiding;
mod marking;
mod own;
mod pictures;
mod random;
mod recorded;
mod screen;
mod shells;
mod viewing;

use std::num::{NonZeroU16, NonZeroU32};

use vibeterm_core::{CellSize, GridSize};
use vibeterm_vt::{Colours, CursorShape, Settings, Terminal};

const CELL: CellSize = CellSize {
    width: NonZeroU32::new(10).unwrap(),
    height: NonZeroU32::new(20).unwrap(),
};

fn sized(columns: u16, rows: u16) -> GridSize {
    GridSize {
        columns: NonZeroU16::new(columns).unwrap(),
        rows: NonZeroU16::new(rows).unwrap(),
    }
}

fn terminal(columns: u16, rows: u16) -> Terminal {
    Terminal::new(
        Settings {
            size: sized(columns, rows),
            cell: CELL,
            scrollback_lines: 100,
            cursor: CursorShape::Block,
            cursor_blinks: false,
        },
        Colours::default(),
    )
}

fn feed(terminal: &mut Terminal, text: &str) {
    let mut rest = text.as_bytes();

    while !rest.is_empty() {
        let read = terminal.read(rest);

        rest = &rest[read.length..];

        if let Some(job) = read.job {
            terminal.take_picture(job.done());
        }
    }
}

fn fed(columns: u16, rows: u16, text: &str) -> Terminal {
    let mut terminal = terminal(columns, rows);

    feed(&mut terminal, text);
    terminal
}

fn answered(terminal: &mut Terminal, text: &str) -> String {
    feed(terminal, text);
    String::from_utf8(terminal.take_replies()).unwrap()
}
