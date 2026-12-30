use vibeterm_vt::{Doing, Event, Outcome, Progress, Scroll, Terminal};

use crate::{answered, fed, feed, terminal};

fn command(prompt: &str, output: &str, code: i32) -> String {
    format!("\x1b]133;A\x07$ {prompt}\r\n\x1b]133;C\x07{output}\r\n\x1b]133;D;{code}\x07")
}

fn session() -> Terminal {
    fed(
        20,
        4,
        &[
            command("one", "1\r\n2\r\n3", 0),
            command("two", "4\r\n5\r\n6", 1),
            "\x1b]133;A\x07$ ".to_owned(),
        ]
        .concat(),
    )
}

fn first_line(terminal: &Terminal) -> u64 {
    terminal.first_line_seen()
}

#[test]
fn a_command_that_ends_is_told_of_with_how_it_went() {
    let mut terminal = fed(
        40,
        4,
        "\x1b]133;A\x07$ \x1b]133;C;cmdline_url=make%20all\x07\r\n\x1b]133;D;2\x07",
    );

    let events = terminal.take_events();

    assert!(events.iter().any(|event| matches!(
        event,
        Event::CommandEnded { line: Some(line), code: Some(2), .. } if line == "make all"
    )));
}

#[test]
fn a_prompt_without_a_command_ends_nothing() {
    let mut terminal = fed(20, 4, "\x1b]133;D;1\x07\x1b]133;A\x07$ ");

    assert_eq!(terminal.take_events(), []);
}

#[test]
fn prompts_are_gone_to_one_by_one_and_the_last_step_is_the_bottom() {
    let mut terminal = session();

    assert_eq!(first_line(&terminal), 5);
    assert!(terminal.go_to_a_prompt(true));
    assert_eq!(first_line(&terminal), 4);
    assert!(terminal.go_to_a_prompt(true));
    assert_eq!(first_line(&terminal), 0);
    assert!(!terminal.go_to_a_prompt(true));

    assert!(terminal.go_to_a_prompt(false));
    assert_eq!(first_line(&terminal), 4);
    assert!(terminal.go_to_a_prompt(false));
    assert!(!terminal.is_scrolled_back());
}

#[test]
fn the_output_of_the_last_command_seen_is_taken_whole() {
    let mut terminal = session();

    assert_eq!(
        terminal.text_of_the_last_output().as_deref(),
        Some("4\n5\n6")
    );

    terminal.scroll(Scroll::ToTheTop);

    assert_eq!(
        terminal.text_of_the_last_output().as_deref(),
        Some("1\n2\n3")
    );
}

#[test]
fn how_a_command_went_stays_by_its_prompt_over_a_resize() {
    let mut terminal = session();

    terminal.resize(crate::sized(9, 12), crate::CELL);
    terminal.scroll(Scroll::ToTheTop);

    let mut view = vibeterm_vt::View::new(terminal.size(), crate::CELL);

    terminal.look(&mut view, None);

    let outcomes: Vec<Outcome> = view
        .rows
        .iter()
        .filter_map(|seen| seen.row.outcome())
        .collect();

    assert_eq!(outcomes, [Outcome::WentWell, Outcome::Failed]);
}

#[test]
fn a_prompt_knows_how_its_command_went_and_one_that_runs_has_not_ended() {
    let mut terminal = fed(
        20,
        8,
        &[
            command("one", "1\r\n2", 101),
            "\x1b]133;A\x07$ two\r\n\x1b]133;C\x07on it".to_owned(),
        ]
        .concat(),
    );

    let mut view = vibeterm_vt::View::new(terminal.size(), crate::CELL);

    terminal.look(&mut view, None);

    assert_eq!(view.rows[0].row.outcome(), Some(Outcome::Failed));
    assert_eq!(view.rows[3].row.outcome(), Some(Outcome::Running));
    assert_eq!(view.rows[0].row.ended().unwrap().code, 101);
    assert_eq!(view.rows[3].row.ended(), None);
    assert_eq!(view.failed, [0.0]);
}

#[test]
fn the_failed_commands_of_the_scrollback_are_known_by_their_place_and_go_with_it() {
    let mut terminal = fed(20, 4, &command("bad", "1\r\n2\r\n3\r\n4\r\n5\r\n6", 1));

    let mut view = vibeterm_vt::View::new(terminal.size(), crate::CELL);

    terminal.look(&mut view, None);

    assert_eq!(view.failed, [0.0]);

    terminal.resize(crate::sized(12, 3), crate::CELL);
    terminal.look(&mut view, None);

    assert_eq!(view.failed, [0.0]);

    terminal.forget_the_scrollback();
    terminal.look(&mut view, None);

    assert!(view.failed.is_empty());
}

#[test]
fn a_program_that_asks_whether_its_state_is_shown_is_told_what_is_understood() {
    let mut terminal = fed(20, 4, "");

    assert_eq!(
        answered(&mut terminal, "\x1b]7501;?\x1b\\"),
        "\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x1b\\"
    );
}

#[test]
fn a_prompt_ends_the_progress_and_the_work_of_a_program_that_died() {
    let mut terminal = fed(20, 4, "\x1b]9;4;3\x07\x1b]7501;state=working\x07");

    assert_eq!(terminal.progress(), Progress::Going);
    assert_eq!(terminal.status().unwrap().doing, Doing::Working);

    feed(&mut terminal, "\x1b]133;A\x07");

    assert_eq!(terminal.progress(), Progress::None);
    assert_eq!(terminal.status(), None);
}

#[test]
fn colours_are_set_asked_and_forgotten_by_their_names() {
    let mut terminal = fed(20, 4, "\x1b]21;foreground=#102030;1=rgb:ff/00/00\x07");

    assert_eq!(
        answered(&mut terminal, "\x1b]21;foreground=?;1=?;visual_bell=?\x07"),
        "\x1b]21;foreground=rgb:1010/2020/3030;1=rgb:ffff/0000/0000;visual_bell=?\x07"
    );
    assert_eq!(
        answered(
            &mut terminal,
            "\x1b]21;foreground;1=\x07\x1b]21;foreground=?;1=?\x07"
        ),
        "\x1b]21;foreground=rgb:ffff/ffff/ffff;1=rgb:0000/0000/0000\x07"
    );
}

#[test]
fn the_output_under_a_line_is_that_of_its_own_command() {
    let mut terminal = terminal(40, 20);

    feed(&mut terminal, &command("one", "first\r\nof two", 0));
    feed(
        &mut terminal,
        "\x1b]133;A\x07$ true\r\n\x1b]133;C\x07\x1b]133;D;0\x07",
    );
    feed(&mut terminal, &command("two", "second", 0));
    feed(&mut terminal, "\x1b]133;A\x07$ ");

    for (line, wanted) in [
        (0, Some("first\nof two")),
        (1, Some("first\nof two")),
        (2, Some("first\nof two")),
        (3, None),
        (4, Some("second")),
        (5, Some("second")),
        (6, None),
        (12, None),
    ] {
        assert_eq!(
            terminal.text_of_the_output_at(line).as_deref(),
            wanted,
            "{line}"
        );
    }

    assert!(terminal.select_the_output_at(1));
    assert_eq!(terminal.selected_text().as_deref(), Some("first\nof two"));
}

#[test]
fn a_last_command_that_wrote_nothing_has_no_output_to_take() {
    let mut terminal = terminal(40, 20);

    feed(
        &mut terminal,
        "\x1b]133;A\x07$ true\r\n\x1b]133;C\x07\x1b]133;D;0\x07\x1b]133;A\x07$ ",
    );

    assert_eq!(terminal.text_of_the_last_output(), None);
}
