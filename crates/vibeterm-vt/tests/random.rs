use std::{
    env, fs,
    time::{Duration, Instant},
};

use vibeterm_vt::{By, Edge, LinkSeen, Point, Row, Scroll, Step, Terminal, View};

use crate::{CELL, feed, sized, terminal};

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
const SAID: [&str; 60] = [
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
    "\x1b]17;#102030\x07",
    "\x1b]19;#405060\x07",
    "\x1b]117\x07\x1b]119\x07",
    "\x1b]21;selection_background=?;selection_foreground=?\x1b\\",
    "\x1b]22;>pointer,wait\x1b\\",
    "\x1b]22;<\x1b\\",
    "\x1b]22;?__current__,pointer,bogus\x1b\\",
    "\x1b[#P",
    "\x1b[#Q",
    "\x1b[#R",
    "\x1b]30001\x1b\\\x1b]30101\x1b\\",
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

#[test]
fn many_lines_at_once_leave_what_the_same_lines_leave_byte_by_byte() {
    const BEFORE: [&str; 14] = [
        "",
        "",
        "\x1b[2;5r\x1b[5H",
        "\x1b[1;4r\x1b[4H",
        "\x1b[?1049h",
        "\x1b[41m",
        "\x1b[?7l",
        "\x1b[2;9r\x1b[9;3H",
        "\x1b[4h",
        "\x1b[1;32m",
        "\x1b[1\"q",
        "\x1b[?2027h",
        "\x1b[4G\x1bH\x1b[9G\x1bH\r",
        "\x1b[?5W\x1b[3g",
    ];
    const WITHIN: [&str; 24] = [
        "\x1b[31m",
        "\x1b[1;38;5;9m",
        "\x1b[38;2;1;2;3m",
        "\x1b[m",
        "\x1b[0m",
        "\x1b[39;22m",
        "\x1b[m\x1b[K",
        "\x1b[K",
        "\x1b[48;5;4m\x1b[K",
        "\x1b[42m\x1b[K\x1b[49m",
        "\x1b[4:3m",
        "\x1b[1\"q",
        "\t",
        "\t\t",
        "\x1b[9G",
        "\x1b[2C",
        "é─✓",
        "漢字",
        "\x1b[44m",
        "\x1b[58;5;3m",
        "e\u{301}",
        "🇫🇷👩\u{200d}👧",
        "\r",
        "\x1b[2D",
    ];

    for seed in 1..=LEAST_ROUNDS {
        let mut random = Random(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let mut at_once = terminal(12, 9);
        let mut by_bytes = terminal(12, 9);

        for _ in 0..4 {
            let mut text = BEFORE[random.below(BEFORE.len())].to_owned();

            let is_styled = random.below(3) > 0;

            for _ in 0..random.below(200) {
                let letter = char::from(b'!' + random.below(94) as u8);
                let is_long = random.below(40) == 0;
                let length = random.below(if is_long { 20 } else { 13 });

                text.extend((0..length).map(|place| if place % 5 == 3 { ' ' } else { letter }));

                if is_styled {
                    let common = if random.below(60) == 0 {
                        WITHIN.len()
                    } else {
                        18
                    };

                    for _ in 0..random.below(4) {
                        text.push_str(WITHIN[random.below(common)]);
                        text.extend((0..random.below(5)).map(|_| letter));
                    }

                    if random.below(30) > 0 {
                        text.push_str("\x1b[m");
                    }
                }

                text.push_str(if random.below(90) == 0 {
                    "é\n"
                } else {
                    "\r\n"
                });
            }

            at_once.read(text.as_bytes());

            for byte in text.as_bytes() {
                by_bytes.read(&[*byte]);
            }

            let lines = random.below(30);

            for terminal in [&mut at_once, &mut by_bytes] {
                terminal.scroll(Scroll::Up(lines));
            }

            assert_eq!(at_once.cursor(), by_bytes.cursor(), "seed {seed}");
            assert_eq!(
                everything(&mut at_once),
                everything(&mut by_bytes),
                "seed {seed}"
            );

            for terminal in [&mut at_once, &mut by_bytes] {
                feed(terminal, "\x1b[3b");
            }
        }
    }
}

fn everything(terminal: &mut Terminal) -> (usize, String, Vec<Row>) {
    let mut view = View::new(terminal.size(), CELL);

    terminal.look(&mut view, None);

    let shown = view.rows.into_iter().map(|seen| seen.row).collect();

    terminal.select_all();

    let text = terminal.selected_text().unwrap_or_default();

    terminal.select_nothing();
    (view.lines_kept, text, shown)
}
