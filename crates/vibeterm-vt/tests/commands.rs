use std::path::PathBuf;

use vibeterm_vt::{Clipboard, Event, Notification, Occasion, Progress, Urgency};

use crate::{answered, fed, terminal};

fn events(text: &str) -> Vec<Event> {
    fed(20, 4, text).take_events()
}

fn notification(title: &str, body: &str) -> Notification {
    Notification {
        title: title.to_owned(),
        body: body.to_owned(),
        occasion: Occasion::WhenUnfocused,
        ..Notification::default()
    }
}

#[test]
fn a_title_is_told_without_its_controls_and_comes_back_off_the_stack() {
    assert_eq!(
        events("\x1b]0;one\ttwo\x07"),
        [Event::Titled("onetwo".to_owned())]
    );
    assert_eq!(
        events("\x1b]2;a\x07\x1b[22;0t\x1b]2;b\x07\x1b[23;0t").last(),
        Some(&Event::Titled("a".to_owned()))
    );
}

#[test]
fn each_way_to_notify_says_the_same() {
    assert_eq!(
        events("\x1b]9;done\x07"),
        [Event::Notified(notification("", "done"))]
    );
    assert_eq!(
        events("\x1b]777;notify;Build;done; all of it\x07"),
        [Event::Notified(notification("Build", "done; all of it"))]
    );
    assert_eq!(
        events(
            "\x1b]99;i=7:d=0;Bu\x07\x1b]99;i=7:d=0;ild\x07\x1b]99;i=7:p=body:e=1:u=2:o=unfocused:a=report;ZG9uZQ==\x07"
        ),
        [Event::Notified(Notification {
            id: Some("7".to_owned()),
            urgency: Urgency::Critical,
            is_reported_when_pressed: true,
            ..notification("Build", "done")
        })]
    );
    assert_eq!(events("\x07"), [Event::Rang]);
}

#[test]
fn a_program_that_asks_what_notifications_can_do_is_told() {
    let told = answered(&mut terminal(20, 4), "\x1b]99;i=a:p=?;\x1b\\");

    assert!(told.starts_with("\x1b]99;i=a:p=?;"), "{told:?}");
    assert!(told.ends_with("\x1b\\"));
}

#[test]
fn close_reporting_is_parsed_with_its_cleaned_id_and_kept_over_chunks() {
    let reported = events("\x1b]99;i=a!b_1:c=1:d=0;Ti\x07\x1b]99;i=a!b_1:p=body;Body\x07");
    let turned_off = events("\x1b]99;i=job:c=1:d=0;One\x07\x1b]99;i=job:c=0:p=body;Two\x07");
    let dirty_id = events("\x1b]99;i=!!!:c=1;Hello\x07");

    assert_eq!(
        reported,
        [Event::Notified(Notification {
            id: Some("ab_1".to_owned()),
            title: "Ti".to_owned(),
            body: "Body".to_owned(),
            is_reported_when_closed: true,
            ..Notification::default()
        })]
    );
    assert_eq!(
        turned_off,
        [Event::Notified(Notification {
            id: Some("job".to_owned()),
            title: "One".to_owned(),
            body: "Two".to_owned(),
            is_reported_when_closed: false,
            ..Notification::default()
        })]
    );
    assert_eq!(
        dirty_id,
        [Event::Notified(Notification {
            id: None,
            title: "Hello".to_owned(),
            is_reported_when_closed: true,
            ..Notification::default()
        })]
    );
}

#[test]
fn progress_is_not_taken_for_a_notification() {
    assert_eq!(
        events("\x1b]9;4;1;40\x07\x1b]9;4;1;40\x07\x1b]9;4;3\x07\x1b]9;4;0\x07\x1b]9;9;/tmp\x07"),
        [
            Event::Progressed(Progress::Percent(40)),
            Event::Progressed(Progress::Going),
            Event::Progressed(Progress::None),
        ]
    );
}

#[test]
fn the_folder_is_read_with_its_escapes() {
    let terminal = fed(20, 4, "\x1b]7;file://box/home/a%20b/%c3%a9%\x07");
    let folder = terminal.folder().unwrap();

    assert_eq!(folder.host, "box");
    assert_eq!(folder.path, PathBuf::from("/home/a b/é%"));
}

#[test]
fn text_is_copied_where_a_program_says() {
    assert_eq!(
        events("\x1b]52;c;bWF1dmU=\x07"),
        [Event::Copied {
            to: Clipboard::Clipboard,
            text: "mauve".to_owned()
        }]
    );
    assert_eq!(
        events("\x1b]52;p;bWF1dmU\x07"),
        [Event::Copied {
            to: Clipboard::Primary,
            text: "mauve".to_owned()
        }]
    );
    assert_eq!(events("\x1b]52;c;!!!\x07"), []);
}

#[test]
fn a_link_covers_what_is_written_until_it_ends() {
    let terminal = fed(
        20,
        1,
        "a\x1b]8;id=x;https://example.org\x07bc\x1b[0md\x1b]8;;\x07e",
    );
    let row = terminal.grid().whole_row(0);
    let linked: Vec<bool> = (0..5)
        .map(|column| row.more(column).is_some_and(|more| more.link.is_some()))
        .collect();

    assert_eq!(linked, [false, true, true, true, false]);
}

#[test]
fn a_link_with_an_endless_name_is_a_link_without_one() {
    let terminal = fed(
        10,
        2,
        &format!("\x1b]8;id={};http://a\x1b\\x", "n".repeat(1000)),
    );
    let link = terminal.grid().whole_row(0).more(0).unwrap().link.clone();

    assert_eq!(link.unwrap().id, None);
}
