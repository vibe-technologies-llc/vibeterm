use std::{
    env, fs,
    time::{Duration, Instant},
};

use vibeterm_vt::{By, Edge, LinkSeen, Point, Scroll, Step, Terminal, View};

use crate::{CELL, sized, terminal};

const SECONDS_VARIABLE: &str = "VIBETERM_RANDOM_SECONDS";
const LEAST_ROUNDS: u64 = 300;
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
const SAID: [&str; 49] = [
    "\x1b]133;A\x07",
    "\x1b]133;C\x07",
    " src/a.rs:3:4) 'b c' https://d.e ",
    "\x1b[",
    "\x1b]",
    "\x1bP",
    "\x1b_G",
    "\x1b\\",
    "\x07",
    "\x18",
    ";",
    ":",
    "?",
    "\x1b[?1049h",
    "\x1b[?1049l",
    "\x1b[?69h",
    "\x1b[3;9s",
    "\x1b[2;5r",
    "\x1b[?6h",
    "\x1b[?45h",
    "\x1b[?1045h",
    "\x1b[?2026h",
    "\x1b[?2026l",
    "\x1b[?2027h",
    "\x1b[4h",
    "\x1b[?7l",
    "\x1b[99999;99999H",
    "\x1b[65535C",
    "\x1b[65535S",
    "\x1b[65535T",
    "\x1b[65535L",
    "\x1b[65535@",
    "\x1b[65535P",
    "\x1b[65535X",
    "\x1b[65535b",
    "\x1b[65535I",
    "\x1b[65535Z",
    "\x1bM\x1bM\x1b6\x1b9",
    "\x1b[1\"q",
    "\x1b[?J\x1b[?2K",
    "\x1bc",
    "\x1b[!p",
    "\x1b]8;id=a;http://a\x1b\\",
    "\x1b]8;;\x1b\\",
    "\x1b_Ga=T,f=32,s=1,v=1,i=1,c=3,r=2;AAAAAA==\x1b\\",
    "\x1b_Ga=d,d=A\x1b\\",
    "\x1b[38;5;1m\u{10eeee}\u{305}\u{305}",
    "漢字👨\u{200d}👩\u{200d}👧e\u{301}🇫🇷",
    "\r\n",
];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, most: usize) -> usize {
        (self.next() % most as u64) as usize
    }
}

fn written(random: &mut Random, recorded: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();

    for _ in 0..random.below(40) {
        match random.below(5) {
            0 => bytes.push(random.next() as u8),
            1 => bytes.extend((0..random.below(200)).map(|_| b' ' + random.below(95) as u8)),

            2 => {
                let start = random.below(recorded.len());
                let end = (start + random.below(400)).min(recorded.len());

                bytes.extend_from_slice(&recorded[start..end]);
            }

            _ => bytes.extend_from_slice(SAID[random.below(SAID.len())].as_bytes()),
        }
    }

    if !bytes.is_empty() && random.below(3) == 0 {
        let place = random.below(bytes.len());

        bytes[place] = random.next() as u8;
    }

    bytes
}

fn use_it(terminal: &mut Terminal, view: &mut View, random: &mut Random) {
    let size = terminal.size();
    let mut point = || Point {
        line: random.next() % 200,
        column: random.below(usize::from(size.columns.get())) as u16,
        is_past_the_middle: random.below(2) == 0,
    };

    let (from, to) = (point(), point());
    let link: Option<LinkSeen> = terminal.link_at(from.line, from.column);

    match random.below(12) {
        0 => terminal.resize(
            sized(1 + random.below(60) as u16, 1 + random.below(20) as u16),
            CELL,
        ),
        1 => terminal.scroll(Scroll::Up(random.below(50))),
        2 => terminal.scroll(Scroll::ToTheBottom),
        3 => terminal.select(
            [By::Letter, By::Word, By::Line, By::Block][random.below(4)],
            from,
        ),
        4 => terminal.select_to(to),

        5 => {
            terminal.search("a");
            terminal.next_match(random.below(2) == 0);
        }

        6 => terminal.keep_lines(random.below(100)),
        7 => terminal.begin_marking(),
        8 => terminal.pick([By::Letter, By::Line, By::Block][random.below(3)]),
        9 => terminal.step_the_marker(STEPS[random.below(STEPS.len())], random.below(2) == 0),
        10 => terminal.go_to_the_other_end(),
        _ => terminal.stop_searching(),
    }

    terminal.paths_at(from.line, from.column);
    terminal.reach(Edge {
        line: to.line,
        column: to.column,
    });

    if random.below(8) == 0 {
        terminal.everything_found();
    }

    terminal.selected_text();
    terminal.look(view, link.as_ref());
}

#[test]
fn nothing_a_program_writes_breaks_the_terminal() {
    let recorded = fs::read("tests/recorded/claude-code.bytes").unwrap();
    let longest = env::var(SECONDS_VARIABLE)
        .ok()
        .and_then(|seconds| seconds.parse().ok())
        .map(Duration::from_secs);
    let begun = Instant::now();
    let mut seed = 0;

    while seed < LEAST_ROUNDS || longest.is_some_and(|longest| begun.elapsed() < longest) {
        seed += 1;

        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut terminal = terminal(20, 6);

        let mut view = View::new(terminal.size(), CELL);

        for _ in 0..20 {
            let bytes = written(&mut random, &recorded);
            let mut left = bytes.as_slice();

            while !left.is_empty() {
                let read = terminal.read(left);

                assert!(
                    read.length > 0 || read.job.is_some(),
                    "stuck at seed {seed}"
                );

                left = &left[read.length..];

                if let Some(job) = read.job {
                    terminal.take_picture(job.done());
                }
            }

            assert!(terminal.size().holds(terminal.cursor()), "seed {seed}");

            use_it(&mut terminal, &mut view, &mut random);

            assert!(terminal.size().holds(terminal.cursor()), "seed {seed}");

            terminal.take_events();
            terminal.take_replies();
        }
    }
}
