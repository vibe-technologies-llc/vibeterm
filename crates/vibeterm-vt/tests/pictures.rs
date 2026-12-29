use vibeterm_core::Position;
use vibeterm_vt::{Scroll, Shown, Terminal, View};

use crate::{CELL, answered, fed, feed, sized};

const FOUR_BY_TWO: &str = "f=32,s=4,v=2;AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";

fn shown(terminal: &mut Terminal) -> Vec<Shown> {
    let mut view = View::new(terminal.size(), CELL);

    terminal.look(&mut view, None);
    view.pictures
}

#[test]
fn a_query_is_answered_and_leaves_nothing() {
    let mut terminal = fed(20, 5, "");

    assert_eq!(
        answered(
            &mut terminal,
            &format!("\x1b_Ga=q,i=31,{FOUR_BY_TWO}\x1b\\")
        ),
        "\x1b_Gi=31;OK\x1b\\"
    );
    assert_eq!(
        answered(
            &mut terminal,
            "\x1b_Ga=q,i=31,t=f,f=32,s=4,v=2;L25vd2hlcmU=\x1b\\"
        ),
        "\x1b_Gi=31;EBADF:not a picture that can be read\x1b\\"
    );
    assert!(answered(&mut terminal, "\x1b_Ga=p,i=31\x1b\\").contains("ENOENT"));
    assert_eq!(answered(&mut terminal, "\x1b_Ga=p,i=31,q=2\x1b\\"), "");
}

#[test]
fn a_picture_is_placed_at_the_cursor_which_goes_past_it() {
    let mut terminal = fed(
        20,
        5,
        &format!("ab\x1b_Ga=T,i=1,c=3,r=2,{FOUR_BY_TWO}\x1b\\"),
    );
    let pictures = shown(&mut terminal);

    assert_eq!(pictures.len(), 1);
    assert_eq!((pictures[0].on.x, pictures[0].on.y), (20.0, 0.0));
    assert_eq!((pictures[0].on.width, pictures[0].on.height), (30.0, 40.0));
    assert_eq!(terminal.cursor(), Position { row: 1, column: 5 });
}

#[test]
fn a_picture_scrolls_with_the_text_and_into_the_history() {
    let mut terminal = fed(
        20,
        3,
        &format!("\x1b_Ga=T,i=1,C=1,{FOUR_BY_TWO}\x1b\\one\r\n\r\n\r\n\r\n"),
    );

    assert!(shown(&mut terminal).is_empty());

    terminal.scroll(Scroll::ToTheTop);

    assert_eq!(shown(&mut terminal)[0].on.y, 0.0);

    terminal.scroll(Scroll::ToTheBottom);
    feed(&mut terminal, "\x1b[3J");
    terminal.scroll(Scroll::ToTheTop);

    assert!(shown(&mut terminal).is_empty());
}

#[test]
fn clearing_the_screen_and_deleting_take_pictures_away() {
    let sent = format!("\x1b_Ga=T,i=1,C=1,{FOUR_BY_TWO}\x1b\\\x1b_Ga=p,i=1,p=2,C=1\x1b\\");

    for (sent_after, left) in [
        ("", 2),
        ("\x1b[2J", 0),
        ("\x1b_Ga=d\x1b\\", 0),
        ("\x1b_Ga=d,d=i,i=1,p=2\x1b\\", 1),
        ("\x1b_Ga=d,d=i,i=9\x1b\\", 2),
        ("\x1b_Ga=d,d=c\x1b\\", 0),
        ("\x1b_Ga=d,d=x,x=2\x1b\\", 2),
    ] {
        let mut terminal = fed(20, 5, &format!("{sent}{sent_after}"));

        assert_eq!(shown(&mut terminal).len(), left, "{sent_after:?}");
    }
}

#[test]
fn a_picture_by_placeholder_is_where_its_cells_are() {
    let row = |mark: &str| format!("\u{10eeee}{mark}\u{305}\u{10eeee}{mark}\u{30d}");
    let mut terminal = fed(
        20,
        6,
        &format!(
            "\x1b_Ga=T,U=1,q=2,i=42,c=2,r=2,{FOUR_BY_TWO}\x1b\\\x1b[2;4H\x1b[38;5;42m{}\x1b[3;4H{}\x1b[39m",
            row("\u{305}"),
            row("\u{30d}")
        ),
    );
    let pictures = shown(&mut terminal);

    assert_eq!(pictures.len(), 2);
    assert_eq!(pictures[0].on.x, 30.0);
    assert_eq!(pictures[0].on.width, 20.0);
    assert_eq!(pictures[0].on.y + pictures[0].on.height, pictures[1].on.y);
    assert_eq!(pictures[0].source.height + pictures[1].source.height, 2.0);

    feed(&mut terminal, "\x1b[3;4H  ");

    assert_eq!(shown(&mut terminal).len(), 1);
}

#[test]
fn a_picture_keeps_its_line_when_the_window_narrows() {
    let mut terminal = fed(
        8,
        4,
        &format!("abcdefgh\r\n\x1b_Ga=T,i=1,C=1,{FOUR_BY_TWO}\x1b\\x"),
    );

    terminal.resize(sized(4, 4), CELL);

    assert_eq!(shown(&mut terminal)[0].on.y, 40.0);
}

#[test]
fn a_picture_command_that_is_nonsense_is_passed_over() {
    let mut terminal = fed(
        20,
        5,
        "\x1b_G\x1b\\\x1b_Ga=T,i=1,s=4294967295,v=4294967295;AAAA\x1b\\\x1b_Ga=p,c=4294967295,r=4294967295,i=1\x1b\\\x1b_Xother\x1b\\ok",
    );

    assert!(shown(&mut terminal).is_empty());
    assert_eq!(terminal.text_seen()[0], "ok");
}
