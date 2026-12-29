use std::{fs, path::Path};

use vibeterm_vt::Terminal;

use crate::terminal;

const COLUMNS: u16 = 100;
const ROWS: u16 = 40;
const RECORDED: &str = "tests/recorded";
const PIECES: [usize; 4] = [1, 7, 1000, usize::MAX];

fn replayed(bytes: &[u8], piece: usize) -> (Terminal, String) {
    let mut terminal = terminal(COLUMNS, ROWS);
    let mut replies = Vec::new();

    for piece in bytes.chunks(piece.min(bytes.len())) {
        let mut left = piece;

        while !left.is_empty() {
            let read = terminal.read(left);

            left = &left[read.length..];

            if let Some(job) = read.job {
                terminal.take_picture(job.done());
            }
        }

        replies.extend(terminal.take_replies());
    }

    (terminal, String::from_utf8(replies).unwrap())
}

fn without_ends(screen: &str) -> Vec<&str> {
    screen.trim_end().lines().map(str::trim_end).collect()
}

#[test]
fn every_session_recorded_leaves_the_screen_kept_beside_it_however_it_is_split() {
    let folder = Path::new(RECORDED);
    let mut count = 0;

    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();

        if path.extension().is_none_or(|kind| kind != "bytes") {
            continue;
        }

        let bytes = fs::read(&path).unwrap();
        let kept = fs::read_to_string(path.with_extension("screen")).unwrap();

        for piece in PIECES {
            let (terminal, _) = replayed(&bytes, piece);

            assert_eq!(
                without_ends(&terminal.text_seen().join("\n")),
                without_ends(&kept),
                "{} in pieces of {piece}",
                path.display()
            );
        }

        count += 1;
    }

    assert!(count > 0);
}

#[test]
fn claude_code_is_answered_all_it_asks_and_finds_the_modes_it_set() {
    let bytes = fs::read(Path::new(RECORDED).join("claude-code.bytes")).unwrap();
    let (terminal, replies) = replayed(&bytes, usize::MAX);

    for answer in [
        "\x1b[?2026;2$y",
        "\x1b[?1016;2$y",
        "\x1bP>|vibeterm ",
        "\x1b]11;rgb:",
        "\x1b[?0u",
        "\x1b_Gi=31;OK\x1b\\",
        "\x1b[6;20;10t",
        "\x1b[?62;4;22;52c",
    ] {
        assert!(replies.contains(answer), "{answer:?} not in {replies:?}");
    }

    let modes = terminal.modes();

    assert!(modes.paste_bracketed && modes.focus_told && modes.appearance_told);
    assert!(!modes.synchronized && !modes.cursor_shows);
    assert_eq!((terminal.keyboard_flags(), terminal.other_keys()), (5, 2));
}
