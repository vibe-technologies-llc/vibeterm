use vibeterm_vt::{By, Step, Terminal, View};

use crate::{CELL, fed};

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
