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
fn a_question_about_a_colour_never_puts_what_it_likes_at_the_prompt() {
    let mut terminal = fed(20, 4, "");

    let long = "a".repeat(5000);

    for name in ["\x15echo typed\r", "\n", "two words", "$(id)", "é", &long] {
        assert_eq!(
            answered(&mut terminal, &format!("\x1b]21;{name}=?\x07")),
            "",
            "{name:?}"
        );
    }

    assert_eq!(
        answered(&mut terminal, "\x1b]21;\r=?;visual_bell=?;1\r=?\x07"),
        "\x1b]21;visual_bell=?\x07"
    );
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

fn long_session() -> Terminal {
    fed(
        20,
        4,
        &[
            "\x1b]133;A\x07$ first\r\n\x1b]133;C;cmdline_url=first%0Aline\x07",
            "1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n\x1b]133;D;1\x07",
            "\x1b]133;A\x07$ second\r\n\x1b]133;C\x07a\r\nb\r\nc\r\nd\r\ne\r\nf\r\n",
        ]
        .concat(),
    )
}

#[test]
fn the_command_of_what_is_read_is_known_while_it_is_out_of_sight() {
    let mut terminal = long_session();

    assert_eq!(terminal.command_out_of_sight(), None);

    let seen_from = |terminal: &mut Terminal, line: u64| {
        terminal.go_to_the_line(line);
        terminal.command_out_of_sight()
    };

    assert_eq!(seen_from(&mut terminal, 0), None);

    let first = seen_from(&mut terminal, 1).unwrap();

    assert_eq!(
        (first.begins, first.text.as_str(), first.ended.unwrap().code),
        (0, "first line", 1)
    );
    assert_eq!(seen_from(&mut terminal, 7).unwrap(), first);
    assert_eq!(seen_from(&mut terminal, 8), None);

    let second = seen_from(&mut terminal, 10).unwrap();

    assert_eq!((second.begins, second.text.as_str()), (8, "$ second"));

    let mut view = vibeterm_vt::View::new(terminal.size(), crate::CELL);

    terminal.look(&mut view, None);

    assert_eq!(view.command, Some(second));
}

#[test]
fn a_command_is_known_whole_by_its_output_even_after_a_resize() {
    let mut terminal = long_session();

    assert_eq!(terminal.command_of_the_output_at(3), Some("first\nline"));
    assert_eq!(terminal.command_of_the_output_at(10), None);

    terminal.resize(crate::sized(4, 5), crate::CELL);

    let line = (0..20).find(|line| terminal.command_of_the_output_at(*line).is_some());

    assert_eq!(
        terminal.command_of_the_output_at(line.unwrap()),
        Some("first\nline")
    );
}

#[test]
fn lines_that_come_while_scrolled_back_are_counted_until_the_end_is_seen() {
    let mut terminal = long_session();

    feed(&mut terminal, "x\r\n");

    assert_eq!(terminal.new_lines_below(), 0);

    terminal.scroll(Scroll::Up(5));
    feed(&mut terminal, "x\r\ny\r\nz\r\n");

    assert_eq!(terminal.new_lines_below(), 3);

    terminal.scroll(Scroll::Down(6));

    assert_eq!(terminal.new_lines_below(), 2);

    terminal.scroll(Scroll::ToTheBottom);
    terminal.scroll(Scroll::Up(5));

    assert_eq!(terminal.new_lines_below(), 0);
}

#[test]
fn a_command_is_known_while_it_runs_and_not_once_it_ended() {
    let mut terminal = fed(40, 4, "$ ");

    assert!(!terminal.has_been_prompted());

    feed(
        &mut terminal,
        "\x1b]133;A\x07$ \x1b]133;C;cmdline_url=make%20all\x07",
    );

    assert!(terminal.has_been_prompted());
    assert_eq!(terminal.command_running(), Some("make all"));
    assert!(!terminal.is_at_a_prompt());

    feed(&mut terminal, "\x1b]133;D;0\x07\x1b]133;A\x07$ ");

    assert_eq!(terminal.command_running(), None);
    assert!(terminal.is_at_a_prompt());
}

#[test]
fn lines_found_are_told_newest_first_with_what_was_sought_marked() {
    let long = "x".repeat(60);
    let terminal = fed(
        100,
        4,
        &format!("  error one error\r\nfine\r\n{long} error two\r\nerror three"),
    );
    let mut searching = vibeterm_vt::Searching::new("error");

    while terminal.search_a_piece(&mut searching) {}

    let (count, lines) = terminal.lines_found(searching, 10);
    let told: Vec<(&str, String)> = lines
        .iter()
        .map(|line| {
            let marked = line.text.chars().skip(line.marked.start);

            (line.text.as_str(), marked.take(line.marked.len()).collect())
        })
        .collect();

    assert_eq!(count, 4);
    assert_eq!(
        told,
        [
            ("error three", "error".to_owned()),
            (
                format!("…{} error two", "x".repeat(31)).as_str(),
                "error".to_owned()
            ),
            ("error one error", "error".to_owned()),
        ]
    );
}

#[test]
fn a_line_found_is_told_whole_where_it_wraps() {
    let terminal = fed(10, 4, "connection refused by the far end");
    let mut searching = vibeterm_vt::Searching::new("refused");

    while terminal.search_a_piece(&mut searching) {}

    let (_, lines) = terminal.lines_found(searching, 10);

    assert_eq!(lines[0].text, "connection refused by the far end");
    assert_eq!(lines[0].marked, 11..18);
}
