use vibeterm_core::Position;
use vibeterm_vt::{Scroll, Shown, Terminal, View};

use crate::{CELL, answered, fed, feed, sized, terminal};

const FOUR_BY_TWO: &str = "f=32,s=4,v=2;AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
const A_PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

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

#[test]
fn a_sixel_picture_stands_where_the_cursor_was_and_the_cursor_goes_below() {
    let mut terminal = fed(20, 6, "");

    feed(
        &mut terminal,
        "\r\n  \x1bPq#1;2;100;0;0#1!30~-!30~-!30~-!30~\x1b\\",
    );

    let shown = shown(&mut terminal);

    assert_eq!(shown.len(), 1);
    assert_eq!((shown[0].on.x, shown[0].on.y), (20.0, 20.0));
    assert_eq!((shown[0].on.width, shown[0].on.height), (30.0, 24.0));
    assert_eq!((terminal.cursor().row, terminal.cursor().column), (2, 2));
}

#[test]
fn a_picture_sent_as_iterm_does_keeps_its_shape_in_the_room_it_is_given() {
    let png = A_PIXEL;
    let mut terminal = fed(20, 6, "");

    feed(
        &mut terminal,
        &format!("\x1b]1337;File=inline=1;width=6;height=2:{png}\x07"),
    );
    feed(&mut terminal, &format!("\x1b]1337;File=width=6:{png}\x07"));

    let whole = shown(&mut terminal);

    assert_eq!(whole.len(), 1);
    assert_eq!((whole[0].on.width, whole[0].on.height), (40.0, 40.0));

    feed(
        &mut terminal,
        &format!(
            "\x1b[2J\x1b]1337;MultipartFile=inline=1;height=20px\x07\x1b]1337;FilePart={png}\x07\x1b]1337;FileEnd\x07"
        ),
    );

    let in_parts = shown(&mut terminal);

    assert_eq!(in_parts.len(), 1);
    assert_eq!((in_parts[0].on.width, in_parts[0].on.height), (20.0, 20.0));
}

#[test]
fn a_picture_shown_after_one_that_never_arrived_whole_is_shown() {
    let mut terminal = terminal(10, 4);

    answered(&mut terminal, "\x1b_Ga=t,f=32,s=1,v=1,i=7;AAAAAA==\x1b\\");
    answered(&mut terminal, "\x1b_Ga=t,f=32,s=9,v=9,i=9,m=1;AAAA\x1b\\");

    assert_eq!(
        answered(&mut terminal, "\x1b_Ga=p,i=7\x1b\\"),
        "\x1b_Gi=7;OK\x1b\\"
    );
}

#[test]
fn an_unfinished_kitty_picture_gives_way_to_a_sixel_or_iterm_picture() {
    let begun = "\x1b_Ga=T,i=9,f=32,s=4,v=2,m=1;AAAA\x1b\\";
    let rest = "\x1b_Gm=0;AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\x1b\\";
    let sixel = "\x1bPq#1;2;100;0;0#1!30~-!30~-!30~-!30~\x1b\\";
    let whole_iterm = format!("\x1b]1337;File=inline=1;width=6;height=2:{A_PIXEL}\x07");
    let parted_iterm = format!(
        "\x1b]1337;MultipartFile=inline=1;height=20px\x07\x1b]1337;FilePart={A_PIXEL}\x07\x1b]1337;FileEnd\x07"
    );

    for (picture, expected_size) in [
        (sixel, (30.0, 24.0)),
        (whole_iterm.as_str(), (40.0, 40.0)),
        (parted_iterm.as_str(), (20.0, 20.0)),
    ] {
        let mut terminal = fed(20, 6, "");

        feed(&mut terminal, begun);
        feed(&mut terminal, picture);
        feed(&mut terminal, rest);

        let pictures = shown(&mut terminal);

        assert_eq!(pictures.len(), 1, "{picture:?}");
        assert_eq!(
            (pictures[0].on.width, pictures[0].on.height),
            expected_size,
            "{picture:?}"
        );
        assert!(answered(&mut terminal, "\x1b_Ga=p,i=9\x1b\\").contains("ENOENT"));
    }
}

#[test]
fn deleting_by_number_without_a_number_deletes_nothing() {
    let mut terminal = fed(20, 5, &format!("\x1b_Ga=T,i=1,q=2,C=1,{FOUR_BY_TWO}\x1b\\"));

    feed(&mut terminal, "\x1b_Ga=d,d=n\x1b\\\x1b_Ga=d,d=N\x1b\\");

    assert_eq!(shown(&mut terminal).len(), 1);
    assert_eq!(
        answered(&mut terminal, "\x1b_Ga=p,i=1,p=2,C=1\x1b\\"),
        "\x1b_Gi=1,p=2;OK\x1b\\"
    );
}

#[test]
fn deleting_by_position_or_depth_leaves_placeholder_placements_alone() {
    let row = |mark: &str| format!("\u{10eeee}{mark}\u{305}\u{10eeee}{mark}\u{30d}");
    let setup = format!(
        "\x1b_Ga=T,U=1,q=2,i=42,I=7,c=2,r=2,z=3,{FOUR_BY_TWO}\x1b\\\x1b[2;4H\x1b[38;5;42m{}\x1b[3;4H{}\x1b[39m\x1b[2;4H",
        row("\u{305}"),
        row("\u{30d}")
    );

    for kept_after in [
        "\x1b_Ga=d,d=a\x1b\\",
        "\x1b_Ga=d,d=A\x1b\\",
        "\x1b_Ga=d,d=c\x1b\\",
        "\x1b_Ga=d,d=C\x1b\\",
        "\x1b_Ga=d,d=p,x=4,y=2\x1b\\",
        "\x1b_Ga=d,d=P,x=4,y=2\x1b\\",
        "\x1b_Ga=d,d=q,x=4,y=2,z=3\x1b\\",
        "\x1b_Ga=d,d=Q,x=4,y=2,z=3\x1b\\",
        "\x1b_Ga=d,d=x,x=4\x1b\\",
        "\x1b_Ga=d,d=X,x=4\x1b\\",
        "\x1b_Ga=d,d=y,y=2\x1b\\",
        "\x1b_Ga=d,d=Y,y=2\x1b\\",
        "\x1b_Ga=d,d=z,z=3\x1b\\",
        "\x1b_Ga=d,d=Z,z=3\x1b\\",
    ] {
        let mut terminal = fed(20, 6, &format!("{setup}{kept_after}"));

        assert_eq!(shown(&mut terminal).len(), 2, "{kept_after:?}");
    }

    for removed_after in [
        "\x1b_Ga=d,d=i,i=42\x1b\\",
        "\x1b_Ga=d,d=n,I=7\x1b\\",
        "\x1b_Ga=d,d=r,x=40,y=45\x1b\\",
    ] {
        let mut terminal = fed(20, 6, &format!("{setup}{removed_after}"));

        assert!(shown(&mut terminal).is_empty(), "{removed_after:?}");
    }
}

#[test]
fn a_picture_scrolled_partly_out_of_a_scroll_region_keeps_moving_until_gone() {
    let mut terminal = fed(
        20,
        8,
        &format!("\x1b[3;6r\x1b[3;1H\x1b_Ga=T,i=1,r=3,C=1,{FOUR_BY_TWO}\x1b\\\x1b[6;1H"),
    );

    assert_eq!(shown(&mut terminal)[0].on.y, 40.0);

    feed(&mut terminal, "\n");

    assert_eq!(shown(&mut terminal)[0].on.y, 20.0);

    feed(&mut terminal, "\n");

    assert_eq!(shown(&mut terminal)[0].on.y, 0.0);

    feed(&mut terminal, "\n");

    assert!(shown(&mut terminal).is_empty());
}

#[test]
fn a_picture_that_only_overlaps_a_scroll_region_stays_put() {
    let mut terminal = fed(
        20,
        8,
        &format!("\x1b[1;1H\x1b_Ga=T,i=1,r=4,C=1,{FOUR_BY_TWO}\x1b\\\x1b[3;6r"),
    );

    assert_eq!(shown(&mut terminal)[0].on.y, 0.0);

    feed(&mut terminal, "\x1b[6;1H\n");

    assert_eq!(shown(&mut terminal)[0].on.y, 0.0);

    feed(&mut terminal, "\x1b[3;1H\x1bM");

    assert_eq!(shown(&mut terminal)[0].on.y, 0.0);
}

#[test]
fn a_picture_scrolled_partly_out_of_a_scroll_region_comes_back_when_scrolled_down() {
    let mut terminal = fed(
        20,
        8,
        &format!("\x1b[3;6r\x1b[3;1H\x1b_Ga=T,i=1,r=3,C=1,{FOUR_BY_TWO}\x1b\\\x1b[6;1H"),
    );

    feed(&mut terminal, "\n");

    assert_eq!(shown(&mut terminal)[0].on.y, 20.0);

    feed(&mut terminal, "\x1b[3;1H\x1bM");

    assert_eq!(shown(&mut terminal)[0].on.y, 40.0);

    feed(&mut terminal, "\x1bM");

    assert_eq!(shown(&mut terminal)[0].on.y, 60.0);
}

#[test]
fn a_picture_at_the_top_of_a_fresh_screen_scrolls_out_row_by_row() {
    let mut alternate = fed(
        20,
        6,
        &format!("\x1b[?1049h\x1b[1;1H\x1b_Ga=T,i=1,r=3,C=1,{FOUR_BY_TWO}\x1b\\\x1b[6;1H"),
    );

    assert_eq!(shown(&mut alternate)[0].on.y, 0.0);

    feed(&mut alternate, "\n");

    assert_eq!(shown(&mut alternate)[0].on.y, -20.0);

    feed(&mut alternate, "\n");

    assert_eq!(shown(&mut alternate)[0].on.y, -40.0);

    feed(&mut alternate, "\n");

    assert!(shown(&mut alternate).is_empty());

    let mut main = fed(
        20,
        6,
        &format!("\x1b[1;1H\x1b_Ga=T,i=1,r=3,C=1,{FOUR_BY_TWO}\x1b\\\x1b[1;1H"),
    );

    assert_eq!(shown(&mut main)[0].on.y, 0.0);

    feed(&mut main, "\x1b[M");

    assert_eq!(shown(&mut main)[0].on.y, -20.0);

    feed(&mut main, "\x1b[M");

    assert_eq!(shown(&mut main)[0].on.y, -40.0);

    feed(&mut main, "\x1b[M");

    assert!(shown(&mut main).is_empty());
}
