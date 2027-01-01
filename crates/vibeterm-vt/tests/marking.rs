use vibeterm_vt::{By, Reason, Searching, Sought, Step, Terminal, View};

use crate::{CELL, fed, feed};

fn begun(text: &str) -> Terminal {
    let mut terminal = fed(12, 4, text);

    terminal.begin_marking();
    terminal
}

fn step(terminal: &mut Terminal, steps: &[Step]) {
    for step in steps {
        terminal.step_the_marker(*step, false);
    }
}

fn seen_at(terminal: &mut Terminal) -> (u16, u16) {
    let mut view = View::new(terminal.size(), CELL);

    terminal.look(&mut view, None);

    let at = view.cursor.unwrap().at;

    (at.row, at.column)
}

#[test]
fn what_is_marked_holds_both_its_ends() {
    let mut terminal = begun("one two\r\nthree");

    step(&mut terminal, &[Step::Up, Step::LineStart]);
    terminal.pick(By::Letter);
    step(&mut terminal, &[Step::Right, Step::Right]);

    assert_eq!(terminal.selected_text().as_deref(), Some("one"));

    step(&mut terminal, &[Step::WordRight, Step::LineEnd]);

    assert_eq!(terminal.selected_text().as_deref(), Some("one two"));

    terminal.go_to_the_other_end();
    step(&mut terminal, &[Step::Right]);

    assert_eq!(terminal.selected_text().as_deref(), Some("ne two"));

    terminal.pick(By::Line);
    step(&mut terminal, &[Step::Down]);

    assert_eq!(terminal.selected_text().as_deref(), Some("one two\nthree"));
}

#[test]
fn shift_picks_while_it_is_held_and_a_plain_step_lets_go() {
    let mut terminal = begun("abcd");

    terminal.step_the_marker(Step::LineStart, false);
    terminal.step_the_marker(Step::Right, true);
    terminal.step_the_marker(Step::Right, true);

    assert_eq!(terminal.selected_text().as_deref(), Some("abc"));

    terminal.step_the_marker(Step::Right, false);

    assert_eq!(terminal.selected_text(), None);
    assert!(terminal.is_marking());
}

#[test]
fn a_block_holds_the_columns_of_both_its_ends_whichever_way() {
    let mut terminal = begun("abcd\r\nefgh");

    step(&mut terminal, &[Step::Top, Step::Right, Step::Right]);
    terminal.pick(By::Block);
    step(&mut terminal, &[Step::Down, Step::Left]);

    assert_eq!(terminal.selected_text().as_deref(), Some("bc\nfg"));
}

#[test]
fn words_are_stepped_over_lines_and_back() {
    let mut terminal = begun("one two\r\n\r\n  three");

    step(
        &mut terminal,
        &[Step::Top, Step::WordRight, Step::WordRight],
    );

    assert_eq!(seen_at(&mut terminal), (2, 2));

    step(&mut terminal, &[Step::WordLeft]);

    assert_eq!(seen_at(&mut terminal), (0, 4));

    step(&mut terminal, &[Step::WordLeft, Step::WordLeft]);

    assert_eq!(seen_at(&mut terminal), (0, 0));
}

#[test]
fn the_marker_steps_over_a_wide_letter_and_brings_the_scrollback_with_it() {
    let lines: Vec<String> = (0..20).map(|line| format!("漢{line}")).collect();
    let mut terminal = begun(&lines.join("\r\n"));

    step(&mut terminal, &[Step::LineStart, Step::Right]);

    assert_eq!(seen_at(&mut terminal), (3, 2));

    step(&mut terminal, &[Step::Left, Step::Top]);

    assert_eq!(terminal.text_seen()[0], "漢0");
    assert_eq!(seen_at(&mut terminal), (0, 0));

    step(&mut terminal, &[Step::Bottom]);

    assert_eq!(terminal.text_seen()[3], "漢19");
    assert!(!terminal.is_scrolled_back());
}

fn sought(text: &str, wanted: &str) -> Terminal {
    let mut terminal = begun(text);

    terminal.seek_from_the_marker();
    terminal.search(wanted);
    terminal
}

fn found_here(terminal: &mut Terminal) -> Vec<(usize, u16)> {
    let mut view = View::new(terminal.size(), CELL);

    terminal.look(&mut view, None);

    view.rows
        .iter()
        .enumerate()
        .flat_map(|(row, line)| {
            line.highlights
                .iter()
                .filter(|highlight| highlight.reason == Reason::FoundHere)
                .map(move |highlight| (row, highlight.columns.start))
        })
        .collect()
}

#[test]
fn the_nearest_match_either_way_is_gone_to_and_the_ends_are_gone_round() {
    let mut terminal = sought("ab x\r\nab\r\nx ab\r\nend", "ab");

    step(&mut terminal, &[Step::Top, Step::Down, Step::LineStart]);

    assert!(terminal.go_to_a_match(true));
    assert_eq!(seen_at(&mut terminal), (2, 2));
    assert_eq!(found_here(&mut terminal), [(2, 2)]);

    assert!(terminal.go_to_a_match(true));
    assert_eq!(seen_at(&mut terminal), (0, 0));

    assert!(terminal.go_to_a_match(false));
    assert_eq!(seen_at(&mut terminal), (2, 2));

    assert!(terminal.go_to_a_match(false));
    assert_eq!(seen_at(&mut terminal), (1, 0));

    step(&mut terminal, &[Step::Right]);

    assert_eq!(found_here(&mut terminal), [(1, 0)]);
    assert!(terminal.go_to_a_match(false));
    assert_eq!(seen_at(&mut terminal), (1, 0));

    step(&mut terminal, &[Step::Bottom]);

    assert_eq!(found_here(&mut terminal), []);
}

#[test]
fn what_is_picked_grows_to_the_match_gone_to() {
    let text = "one ab\r\ntwo\r\nxy ab";
    let grown = |by| {
        let mut terminal = sought(text, "ab");

        step(&mut terminal, &[Step::Top, Step::Right]);
        terminal.pick(by);
        terminal.go_to_a_match(true);
        terminal.go_to_a_match(true);
        terminal.selected_text().unwrap()
    };

    assert_eq!(grown(By::Letter), "ne ab\ntwo\nxy a");
    assert_eq!(grown(By::Line), "one ab\ntwo\nxy ab");
    assert_eq!(grown(By::Block), "ne\nwo\ny a");
}

#[test]
fn a_step_to_a_match_lets_go_of_what_was_held() {
    let mut terminal = sought("ab cd ab", "ab");

    step(&mut terminal, &[Step::LineStart]);
    terminal.step_the_marker(Step::Right, true);

    assert!(terminal.go_to_a_match(true));
    assert_eq!(terminal.selected_text(), None);
    assert_eq!(seen_at(&mut terminal), (0, 6));
}

#[test]
fn nothing_found_leaves_the_marker_where_it_is() {
    let mut terminal = sought("abc", "zz");

    assert!(!terminal.go_to_a_match(true));
    assert!(!terminal.go_to_a_match(false));
    assert_eq!(seen_at(&mut terminal), (0, 3));
}

#[test]
fn matches_dropped_from_the_scrollback_are_not_gone_to() {
    let mut terminal = fed(12, 4, "needle\r\n");

    terminal.begin_marking();
    terminal.seek_from_the_marker();
    terminal.search("needle");
    feed(&mut terminal, &"more\r\n".repeat(2_000));

    assert!(!terminal.go_to_a_match(false));
    assert!(!terminal.go_to_a_match(true));

    feed(&mut terminal, "\x1b[?1049h");

    assert!(!terminal.go_to_a_match(true));
}

#[test]
fn a_match_over_a_wrapped_line_is_gone_to_by_its_start() {
    let mut terminal = sought("0123456789abcdef\r\nnext", "abcd");

    assert!(terminal.go_to_a_match(false));
    assert_eq!(seen_at(&mut terminal), (0, 10));

    step(&mut terminal, &[Step::Down]);

    assert_eq!(found_here(&mut terminal), []);

    step(&mut terminal, &[Step::LineStart, Step::Right]);

    assert_eq!(found_here(&mut terminal), [(0, 10), (1, 0)]);
    assert!(terminal.go_to_a_match(true));
    assert_eq!(seen_at(&mut terminal), (0, 10));
}

#[test]
fn matches_that_come_while_seeking_from_the_marker_leave_the_view_where_it_is() {
    let lines: Vec<String> = (0..20).map(|line| format!("line{line}")).collect();
    let mut terminal = begun(&lines.join("\r\n"));

    let search = |terminal: &mut Terminal| {
        let mut searching = Searching::new("line2");

        while terminal.search_a_piece(&mut searching) {}

        terminal.take_matches(searching);
    };

    terminal.seek_from_the_marker();
    search(&mut terminal);

    assert!(!terminal.is_scrolled_back());
    assert_eq!(found_here(&mut terminal), []);

    terminal.seek_apart_from_the_marker();
    search(&mut terminal);

    assert!(terminal.is_scrolled_back());
}

#[test]
fn what_is_sought_is_remembered_for_one_marking() {
    let mut terminal = begun("abc");
    let sought = Sought {
        wanted: "a".to_owned(),
        options: Default::default(),
        is_forward: true,
    };

    terminal.remember_what_is_sought(sought.clone());

    assert_eq!(terminal.what_is_sought(), Some(sought));

    terminal.end_marking();
    terminal.begin_marking();

    assert_eq!(terminal.what_is_sought(), None);
}
