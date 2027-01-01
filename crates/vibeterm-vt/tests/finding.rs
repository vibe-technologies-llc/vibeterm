use std::time::{Duration, Instant};

use vibeterm_vt::{Edge, Found, PathSeen, Reach, Terminal};

use crate::{fed, feed};

fn paths(text: &str, column: u16) -> Vec<(String, Option<u32>, Option<u32>)> {
    let terminal = fed(120, 4, text);

    terminal
        .paths_at(terminal.first_line_seen(), column)
        .into_iter()
        .map(
            |PathSeen {
                 path, line, column, ..
             }| (path, line, column),
        )
        .collect()
}

fn has(text: &str, column: u16, path: &str, line: Option<u32>, at: Option<u32>) -> bool {
    paths(text, column).contains(&(path.to_owned(), line, at))
}

#[test]
fn a_path_is_found_as_programs_write_it() {
    for (text, column, path, line, at) in [
        (
            "  --> src/main.rs:12:5",
            9,
            "src/main.rs",
            Some(12),
            Some(5),
        ),
        ("src/main.rs:12:    let x", 3, "src/main.rs", Some(12), None),
        ("src/main.rs:12:let x", 3, "src/main.rs", Some(12), None),
        ("app.ts(3,14): error", 2, "app.ts", Some(3), Some(14)),
        ("● Read(src/lib.rs)", 9, "src/lib.rs", None, None),
        ("+++ b/src/lib.rs", 8, "src/lib.rs", None, None),
        ("see ~/notes.md.", 8, "~/notes.md", None, None),
        (
            "  File \"a b/x.py\", line 7, in f",
            11,
            "a b/x.py",
            Some(7),
            None,
        ),
        ("'My File.txt'  other", 4, "My File.txt", None, None),
        ("Makefile  src", 2, "Makefile", None, None),
        ("x (a).txt y", 4, "(a).txt", None, None),
    ] {
        assert!(
            has(text, column, path, line, at),
            "{:?}",
            paths(text, column)
        );
    }
}

#[test]
fn a_place_without_a_name_is_no_path() {
    for (text, column) in [("a  b", 1), ("cd ..", 4), ("a / b", 2), ("", 5)] {
        assert_eq!(paths(text, column), [], "{text:?}");
    }
}

#[test]
fn a_path_broken_over_rows_is_whole_and_seen_on_both() {
    let terminal = fed(10, 4, "at crates/a/src/lib.rs:4 end");
    let top = terminal.first_line_seen();

    let found = terminal.paths_at(top + 1, 1);

    assert_eq!(found[0].path, "crates/a/src/lib.rs");
    assert_eq!(found[0].line, Some(4));
    assert_eq!(
        found[0].on,
        [(top, 3..10), (top + 1, 0..10), (top + 2, 0..4)]
    );
}

#[test]
fn everything_on_screen_is_found_once_and_in_order() {
    let terminal = fed(
        80,
        5,
        "gone https://gone.org\r\nx\r\n\
         commit 515ee35 (https://a.org/x), \x1b]8;;https://b.org\x07here now\x1b]8;;\x07\r\n\
         M  src/lib.rs and deadbeef and 1234567\r\n\r\nplain words only",
    );
    let found: Vec<String> = terminal
        .everything_found()
        .into_iter()
        .map(|found| match found {
            Found::Address(link) => link.address,
            Found::Commit(link) => format!("commit {}", link.address),
            Found::Path(paths) => paths[0].path.clone(),
            Found::Own(own) => own.link.address,
        })
        .collect();

    assert_eq!(
        found,
        [
            "https://b.org",
            "commit 515ee35",
            "https://a.org/x",
            "src/lib.rs"
        ]
    );
}

#[test]
fn a_screen_made_to_be_slow_to_look_through_is_not() {
    let cells = 60_000;
    let brackets = format!("https://a{}", ")".repeat(cells));
    let quotes = "\"k\",1,".repeat(cells / 6);
    let links: String = (0..4_000)
        .map(|link| format!("\x1b]8;;https://a/{link}\x07x"))
        .collect();

    for text in [&brackets, &quotes, &links] {
        let terminal = fed(200, 50, text);
        let top = terminal.first_line_seen();
        let begun = Instant::now();

        terminal.everything_found();
        terminal.link_at(top, 5);
        terminal.paths_at(top, 5);

        assert!(
            begun.elapsed() < Duration::from_secs(2),
            "{:?} for {:?}",
            begun.elapsed(),
            &text[..20]
        );
    }
}

fn at(terminal: &Terminal, row: u64, column: u16) -> Edge {
    Edge {
        line: terminal.first_line_seen() + row,
        column,
    }
}

fn reached(terminal: &Terminal, row: u64, column: u16) -> Option<Reach> {
    terminal.reach(at(terminal, row, column))
}

#[test]
fn a_click_at_a_prompt_is_as_many_steps_as_letters_between() {
    let mut terminal = fed(10, 4, "\x1b]133;A\x07$ echo 漢字 more\x1b[3D");

    assert_eq!(
        reached(&terminal, 0, 2),
        Some(Reach::ByKeys { left: 9, right: 0 })
    );
    assert_eq!(
        reached(&terminal, 1, 9),
        Some(Reach::ByKeys { left: 0, right: 3 })
    );
    assert_eq!(reached(&terminal, 3, 0), None);

    feed(&mut terminal, "\x1b]133;C\x07");

    assert_eq!(reached(&terminal, 0, 2), None);
}

#[test]
fn a_click_never_takes_what_the_shell_only_suggests() {
    let terminal = fed(
        30,
        2,
        "\x1b]133;A\x07$ gi\x1b[90mt push origin\x1b[39m\x1b[13D",
    );

    assert_eq!(reached(&terminal, 0, 9), None);
    assert_eq!(
        reached(&terminal, 0, 2),
        Some(Reach::ByKeys { left: 2, right: 0 })
    );
}

#[test]
fn a_shell_that_takes_clicks_is_told_where() {
    let terminal = fed(30, 4, "out\r\n\x1b]133;A;click_events=1\x07$ git push");

    assert_eq!(
        reached(&terminal, 1, 3),
        Some(Reach::ByAClick { row: 1, column: 3 })
    );
    assert_eq!(reached(&terminal, 0, 1), None);
}
