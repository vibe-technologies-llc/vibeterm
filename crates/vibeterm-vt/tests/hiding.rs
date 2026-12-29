use vibeterm_vt::{Hidden, Terminal, View};

use crate::{CELL, fed, feed, sized};

const PROMPT: &str = "$ sudo true\r\n[sudo: authenticate] Password: ";

fn seen(terminal: &mut Terminal, view: &mut View, hidden: Option<Hidden<'_>>) -> Vec<String> {
    terminal.look(view, None);

    if let Some(hidden) = hidden {
        terminal.look_at_a_prompt(view, &hidden);
    }

    view.rows
        .iter()
        .map(|seen| seen.row.text_in(0..u16::MAX).trim_end().to_owned())
        .collect()
}

fn hidden(letters: usize) -> Hidden<'static> {
    Hidden {
        line: 1,
        asked: "sudo password",
        letters,
        warning: None,
    }
}

fn cursor(view: &View) -> (u16, u16) {
    let at = view.cursor.unwrap().at;

    (at.row, at.column)
}

#[test]
fn a_prompt_shows_as_many_letters_as_the_program_says_it_took() {
    let mut terminal = fed(60, 4, PROMPT);
    let mut view = View::new(sized(60, 4), CELL);

    let rows = seen(&mut terminal, &mut view, Some(hidden(0)));

    assert_eq!(rows[0], "$ sudo true");
    assert_eq!(rows[1], "   sudo password");
    assert_eq!(cursor(&view), (1, 17));

    feed(&mut terminal, "***");

    let rows = seen(&mut terminal, &mut view, Some(hidden(7)));

    assert_eq!(rows[1], "   sudo password •••");
    assert_eq!(cursor(&view), (1, 20));
}

#[test]
fn a_program_that_says_nothing_back_is_shown_what_was_typed() {
    let mut terminal = fed(60, 4, PROMPT);
    let mut view = View::new(sized(60, 4), CELL);

    let rows = seen(&mut terminal, &mut view, Some(hidden(5)));

    assert_eq!(rows[1], "   sudo password •••••");
}

#[test]
fn a_prompt_that_wraps_in_a_narrow_pane_is_one_and_stays_on_its_row() {
    let mut terminal = fed(24, 5, PROMPT);

    feed(&mut terminal, "****************");

    let (line, said) = terminal.asked_on_the_line().unwrap();

    assert_eq!(line, 1);
    assert!(said.starts_with("[sudo: authenticate]") && said.ends_with('*'));

    let mut view = View::new(sized(24, 5), CELL);

    let rows = seen(&mut terminal, &mut view, Some(hidden(16)));

    assert_eq!(rows[1..], ["   sudo password ••••••", "", "", ""]);
    assert_eq!(cursor(&view), (1, 23));
}

#[test]
fn a_warning_stands_behind_the_letters_where_there_is_room() {
    let warned = Hidden {
        warning: Some("Caps Lock is on"),
        ..hidden(2)
    };

    for (columns, shown) in [
        (60, "   sudo password ••  Caps Lock is on"),
        (30, "   sudo password ••"),
    ] {
        let mut terminal = fed(columns, 4, "$ sudo true\r\nPassword:");
        let mut view = View::new(sized(columns, 4), CELL);

        assert_eq!(seen(&mut terminal, &mut view, Some(warned))[1], shown);
    }
}

#[test]
fn the_line_is_as_the_program_left_it_once_the_prompt_is_over() {
    let mut terminal = fed(60, 4, PROMPT);
    let mut view = View::new(sized(60, 4), CELL);

    seen(&mut terminal, &mut view, Some(hidden(3)));

    let rows = seen(&mut terminal, &mut view, None);

    assert_eq!(rows[1], "[sudo: authenticate] Password:");
    assert!(view.rows[1].has_changed);
    assert!(!view.rows[0].has_changed);
}

#[test]
fn a_prompt_fits_any_width_and_one_out_of_sight_changes_nothing() {
    for columns in 1..40 {
        let mut terminal = fed(columns, 4, "$ sudo true\r\nPassword:");
        let mut view = View::new(sized(columns, 4), CELL);

        seen(&mut terminal, &mut view, Some(hidden(4000)));

        assert!(view.cursor.unwrap().at.column < columns);
    }

    let mut terminal = fed(60, 4, PROMPT);
    let mut view = View::new(sized(60, 4), CELL);
    let elsewhere = Hidden {
        line: 90,
        ..hidden(3)
    };

    let rows = seen(&mut terminal, &mut view, Some(elsewhere));

    assert_eq!(rows[1], "[sudo: authenticate] Password:");
}
