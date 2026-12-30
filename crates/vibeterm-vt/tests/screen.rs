use vibeterm_core::{Position, Rgb};
use vibeterm_vt::{Attributes, Colour, Span, Terminal, Underline};

use crate::{fed, feed, sized};

fn rows(terminal: &Terminal) -> Vec<String> {
    terminal.text_seen()
}

fn at(terminal: &Terminal) -> (u16, u16) {
    let Position { row, column } = terminal.cursor();

    (row, column)
}

#[test]
fn text_wraps_only_when_a_letter_needs_the_next_row() {
    let mut terminal = fed(5, 3, "abcde");

    assert_eq!(rows(&terminal), ["abcde", "", ""]);
    assert_eq!(at(&terminal), (0, 4));

    feed(&mut terminal, "f");

    assert_eq!(rows(&terminal), ["abcde", "f", ""]);
    assert_eq!(rows(&fed(5, 3, "abcde\r\nf")), ["abcde", "f", ""]);
    assert_eq!(rows(&fed(5, 3, "\x1b[?7labcdefg")), ["abcdg", "", ""]);
}

#[test]
fn turning_wrapping_on_after_a_full_row_does_not_wrap_the_next_letter() {
    assert_eq!(rows(&fed(5, 2, "\x1b[?7labcde\x1b[?7hX")), ["abcdX", ""]);
    assert_eq!(rows(&fed(5, 2, "\x1b[?7labcde\x1b[?7hXY")), ["abcdX", "Y"]);
    assert_eq!(rows(&fed(5, 2, "\x1b[?7lééééé\x1b[?7hXY")), ["ééééX", "Y"]);
    assert_eq!(rows(&fed(5, 2, "abcde\x1b[?7l\x1b[?7hXY")), ["abcdX", "Y"]);
}

#[test]
fn a_long_run_wraps_over_several_rows_and_scrolls() {
    let terminal = fed(4, 2, "abcdefghijkl");

    assert_eq!(rows(&terminal), ["efgh", "ijkl"]);
}

#[test]
fn wide_letters_take_two_cells_and_never_straddle_the_edge() {
    let terminal = fed(5, 2, "ab漢字x");

    assert_eq!(rows(&terminal), ["ab漢", "字x"]);
    assert_eq!(terminal.grid().row(0)[2].span, Span::Two);
    assert_eq!(terminal.grid().row(0)[3].span, Span::SecondHalf);
    assert_eq!(terminal.grid().row(0)[4].span, Span::LeftForTheNextRow);
    assert_eq!(at(&terminal), (1, 3));
}

#[test]
fn a_mark_joins_the_letter_before_it_even_at_the_edge() {
    let terminal = fed(3, 2, "abe\u{301}");

    assert_eq!(rows(&terminal), ["abe\u{301}", ""]);
    assert_eq!(rows(&fed(3, 1, "\u{301}a")), ["a"]);
}

#[test]
fn a_flag_is_one_wide_letter_and_two_flags_are_two() {
    let terminal = fed(8, 1, "🇫🇷🇩🇪x");

    assert_eq!(rows(&terminal), ["🇫🇷🇩🇪x"]);
    assert_eq!(terminal.grid().row(0)[0].span, Span::Two);
    assert_eq!(terminal.grid().row(0)[2].span, Span::Two);
    assert_eq!(terminal.grid().row(0)[4].letter, 'x');
}

#[test]
fn clusters_are_one_letter_where_a_program_asks_for_it() {
    let family = "👩\u{200d}🚀";
    let by_letter = fed(12, 1, &format!("{family}x"));
    let by_cluster = fed(12, 1, &format!("\x1b[?2027h{family}x"));

    assert_eq!(at(&by_letter), (0, 5));
    assert_eq!(at(&by_cluster), (0, 3));
    assert_eq!(rows(&by_cluster), [format!("{family}x")]);
    assert_eq!(at(&fed(12, 1, "\x1b[?2027h❤\u{fe0f}x")), (0, 3));
}

#[test]
fn a_sign_widened_by_what_joins_it_keeps_its_own_colours_and_link() {
    let terminal = fed(
        8,
        1,
        "\x1b[?2027h\x1b[1;31;44;58:2::1:2:3m\x1b]8;;https://a.org\x07❤\x1b[0;32;43;58:2::9:8:7m\x1b]8;;https://b.org\x07\u{fe0f}",
    );

    let row = terminal.grid().whole_row(0);
    let first = row.cells()[0];
    let second = row.cells()[1];
    let first_more = row.more(0).unwrap();
    let second_more = row.more(1).unwrap();

    assert_eq!(first.span, Span::Two);
    assert_eq!(second.span, Span::SecondHalf);
    assert!(first.wears_the_same_as(&second));
    assert!(first.attributes.has(Attributes::BOLD));
    assert_eq!(first.foreground, Colour::indexed(1));
    assert_eq!(first.background, Colour::indexed(4));
    assert_eq!(first_more.joined, "\u{fe0f}");
    assert_eq!(second_more.joined, "");
    assert_eq!(first_more.underline, Colour::direct(Rgb::new(1, 2, 3)));
    assert_eq!(second_more.underline, Colour::direct(Rgb::new(1, 2, 3)));
    assert_eq!(
        first_more.link.as_deref().map(|link| link.address.as_str()),
        Some("https://a.org")
    );
    assert_eq!(
        second_more
            .link
            .as_deref()
            .map(|link| link.address.as_str()),
        Some("https://a.org")
    );
}

#[test]
fn the_cursor_goes_where_it_is_sent_and_no_further() {
    for (sent, expected) in [
        ("\x1b[3;4H", (2, 3)),
        ("\x1b[H", (0, 0)),
        ("\x1b[99;99H", (4, 9)),
        ("\x1b[3;4H\x1b[A\x1b[2C", (1, 5)),
        ("\x1b[3;4H\x1b[99A\x1b[99D", (0, 0)),
        ("\x1b[3;4H\x1b[2E", (4, 0)),
        ("\x1b[3;4H\x1b[F", (1, 0)),
        ("\x1b[3;4H\x1b[7G\x1b[2d", (1, 6)),
        ("a\tb", (0, 9)),
        ("\t\t\t", (0, 9)),
        ("\t\x1b[Z", (0, 0)),
        ("\x1b[3;4H\x1b7\x1b[H\x1b8", (2, 3)),
    ] {
        assert_eq!(at(&fed(10, 5, sent)), expected, "{sent:?}");
    }
}

#[test]
fn erasing_reaches_as_far_as_it_is_told() {
    let full = "abcd\r\nefgh\r\nijkl\x1b[2;3H";

    for (sent, expected) in [
        ("\x1b[J", ["abcd", "ef", ""]),
        ("\x1b[1J", ["", "   h", "ijkl"]),
        ("\x1b[2J", ["", "", ""]),
        ("\x1b[K", ["abcd", "ef", "ijkl"]),
        ("\x1b[1K", ["abcd", "   h", "ijkl"]),
        ("\x1b[2K", ["abcd", "", "ijkl"]),
        ("\x1b[X", ["abcd", "ef h", "ijkl"]),
        ("\x1b[P", ["abcd", "efh", "ijkl"]),
        ("\x1b[@", ["abcd", "ef g", "ijkl"]),
        ("\x1b[L", ["abcd", "", "efgh"]),
        ("\x1b[M", ["abcd", "ijkl", ""]),
    ] {
        let terminal = fed(4, 3, &format!("{full}{sent}"));

        assert_eq!(rows(&terminal), expected, "{sent:?}");
    }
}

#[test]
fn what_is_erased_takes_the_colour_behind() {
    let terminal = fed(4, 1, "abcd\x1b[41m\x1b[2K");

    assert_eq!(terminal.grid().row(0)[3].background, Colour::indexed(1));
}

#[test]
fn a_region_scrolls_alone() {
    let mut terminal = fed(3, 5, "a\r\nb\r\nc\r\nd\r\ne\x1b[2;4r\x1b[4;1H\n");

    assert_eq!(rows(&terminal), ["a", "c", "d", "", "e"]);

    feed(&mut terminal, "\x1b[2;1H\x1bM");

    assert_eq!(rows(&terminal), ["a", "", "c", "d", "e"]);

    feed(&mut terminal, "\x1b[S");

    assert_eq!(rows(&terminal), ["a", "c", "d", "", "e"]);

    feed(&mut terminal, "\x1b[5;1H\n");

    assert_eq!(at(&terminal), (4, 0));
    assert_eq!(rows(&terminal)[4], "e");
}

#[test]
fn deleting_the_first_line_leaves_nothing_in_the_history() {
    let mut terminal = fed(3, 2, "a\r\nb\x1b[H\x1b[M");

    terminal.scroll(vibeterm_vt::Scroll::ToTheTop);

    assert_eq!(rows(&terminal), ["b", ""]);
}

#[test]
fn text_within_side_margins_wraps_and_scrolls_within_them() {
    let filled = "......\r\n......\r\n......";
    let terminal = fed(
        6,
        3,
        &format!("{filled}\x1b[?69h\x1b[2;4s\x1b[1;2Habcdefghijkl"),
    );

    assert_eq!(rows(&terminal), [".def..", ".ghi..", ".jkl.."]);
}

#[test]
fn backward_tabulation_stops_at_the_left_margin_or_column_one_when_left_of_it() {
    let mut terminal = fed(20, 1, "\x1b[?69h\x1b[4;18s\x1b[1;17H");

    feed(&mut terminal, "\x1b[Z");

    assert_eq!(at(&terminal), (0, 8));

    feed(&mut terminal, "\x1b[Z");

    assert_eq!(at(&terminal), (0, 3));

    feed(&mut terminal, "\x1b[Z");

    assert_eq!(at(&terminal), (0, 3));

    feed(&mut terminal, "\x1b[?6h\x1b[1;10H\x1b[3Z");

    assert_eq!(at(&terminal), (0, 3));

    feed(&mut terminal, "\x1b[?6l\x1b[1;3H\x1b[Z");

    assert_eq!(at(&terminal), (0, 0));
}

#[test]
fn the_origin_may_be_the_region() {
    let terminal = fed(6, 6, "\x1b[2;4r\x1b[?6h\x1b[2;3Hx\x1b[99;1Hy");

    assert_eq!(rows(&terminal), ["", "", "  x", "y", "", ""]);
}

#[test]
fn a_full_screen_program_leaves_the_screen_as_it_found_it() {
    let mut terminal = fed(6, 2, "shell\x1b[?1049h\x1b[Hvim\r\n\r\n\r\n");

    assert!(terminal.is_alternate());
    assert_eq!(rows(&terminal), ["", ""]);

    feed(&mut terminal, "\x1b[?1049l$");

    assert_eq!(rows(&terminal), ["shell$", ""]);
}

#[test]
fn a_pen_writes_in_the_colours_it_is_given() {
    let terminal = fed(
        12,
        1,
        "\x1b[1;4:3;31;48;5;200;58:2::1:2:3ma\x1b[22;24;38;2;9;8;7;49mb\x1b[91;103mc\x1b[md\x1b[38:2:1:2:3me",
    );
    let cells = terminal.grid().row(0);
    let more = terminal.grid().whole_row(0).more(0).unwrap();

    assert!(cells[0].attributes.has(Attributes::BOLD));
    assert_eq!(cells[0].attributes.underline(), Underline::Curly);
    assert_eq!(cells[0].foreground, Colour::indexed(1));
    assert_eq!(cells[0].background, Colour::indexed(200));
    assert_eq!(more.underline, Colour::direct(Rgb::new(1, 2, 3)));
    assert!(!cells[1].attributes.has(Attributes::BOLD));
    assert_eq!(cells[1].attributes.underline(), Underline::None);
    assert_eq!(cells[1].foreground, Colour::direct(Rgb::new(9, 8, 7)));
    assert_eq!(cells[1].background, Colour::DEFAULT);
    assert_eq!(cells[2].foreground, Colour::indexed(9));
    assert_eq!(cells[2].background, Colour::indexed(11));
    assert_eq!(cells[3].foreground, Colour::DEFAULT);
    assert_eq!(cells[4].foreground, Colour::direct(Rgb::new(1, 2, 3)));
}

#[test]
fn bare_sgr_keeps_the_protection_that_sgr_zero_keeps() {
    let terminal = fed(4, 1, "\x1b[1\"q\x1b[31ma\x1b[0mb\x1b[mc\x1b[?2K");

    let cells = terminal.grid().row(0);

    assert_eq!(rows(&terminal), ["abc"]);
    assert!(cells[1].attributes.has(Attributes::PROTECTED));
    assert!(cells[2].attributes.has(Attributes::PROTECTED));
    assert_eq!(cells[1].foreground, Colour::DEFAULT);
    assert_eq!(cells[2].foreground, Colour::DEFAULT);
}

#[test]
fn lines_are_drawn_from_the_set_a_program_chooses() {
    assert_eq!(rows(&fed(6, 1, "\x1b(0lqk\x1b(Bq")), ["┌─┐q"]);
    assert_eq!(rows(&fed(6, 1, "\x1b)0a\x0eq\x0fq")), ["a─q"]);
}

#[test]
fn a_letter_is_repeated_and_inserted() {
    assert_eq!(rows(&fed(8, 1, "ab\x1b[3b")), ["abbbb"]);
    assert_eq!(rows(&fed(8, 1, "abc\x1b[H\x1b[4hxy")), ["xyabc"]);
}

#[test]
fn a_reset_forgets_everything_but_the_size() {
    let terminal = fed(6, 2, "\x1b[2;2r\x1b[?6;2004h\x1b[31mabc\x1bcx");

    assert_eq!(rows(&terminal), ["x", ""]);
    assert_eq!(terminal.grid().row(0)[0].foreground, Colour::DEFAULT);
    assert!(!terminal.modes().paste_bracketed);
}

#[test]
fn a_resize_keeps_the_cursor_on_its_letter() {
    let mut terminal = fed(10, 4, "0123456789abc\r\n$ ls");

    terminal.resize(sized(5, 4), crate::CELL);

    assert_eq!(rows(&terminal), ["01234", "56789", "abc", "$ ls"]);

    feed(&mut terminal, "X");
    terminal.resize(sized(10, 4), crate::CELL);

    assert_eq!(rows(&terminal), ["0123456789", "abc", "$ lsX", ""]);

    feed(&mut terminal, "Y");

    assert_eq!(rows(&terminal)[2], "$ lsXY");
}

#[test]
fn the_smallest_window_and_hostile_numbers_do_no_harm() {
    let hostile = "漢a\x1b[65535@\x1b[65535P\x1b[65535L\x1b[65535M\x1b[65535S\x1b[65535T\x1b[65535X\x1b[65535b\x1b[65535C\x1b[65535B\x1b[65535I\x1b[65535Z\x1b['}\x1b['~\x1b[ @\x1b[ A\x1b6\x1b9\x1bM\x1bD\x1b[?45h\x1b[65535D\x1b#8";

    for (columns, rows) in [(1, 1), (2, 1), (1, 2), (3, 3)] {
        let mut terminal = fed(columns, rows, hostile);

        feed(&mut terminal, "\x1b[?69h\x1b[1;2s");
        feed(&mut terminal, hostile);
        terminal.resize(sized(2, 5), crate::CELL);
        feed(&mut terminal, hostile);
    }
}

#[test]
fn going_back_wraps_over_a_line_that_was_wrapped_and_over_any_where_asked() {
    let mut wrapped = fed(4, 3, "\x1b[?45habcdef\x08\x08\x08");
    let mut broken = fed(4, 3, "\x1b[?45hab\r\n\x08");

    assert_eq!((wrapped.cursor().row, wrapped.cursor().column), (0, 3));
    assert_eq!((broken.cursor().row, broken.cursor().column), (1, 0));

    feed(&mut wrapped, "\x1b[?45l");
    feed(&mut broken, "\x1b[?1045h\x08");

    assert_eq!((broken.cursor().row, broken.cursor().column), (0, 3));
}

#[test]
fn a_run_of_many_scripts_is_written_as_its_letters_one_by_one_are() {
    let pieces = [
        "héllo 你好 → x",
        "e\u{301}é🚀🇫🇷ñ",
        "日本語日本語日本",
        "a\u{200d}b\u{fe0f}❤\u{fe0f}!",
        "\x1b[1;4H界",
        "\x1b[1;3Hé",
        "\x1b[2;8H你好",
        "\x1b[?7lé你é你\x1b[?7h",
    ];
    let whole = fed(9, 5, &pieces.concat());
    let mut one_by_one = fed(9, 5, "");

    for piece in pieces {
        if piece.starts_with('\x1b') {
            feed(&mut one_by_one, piece);
        } else {
            for letter in piece.chars() {
                feed(&mut one_by_one, "\x1b[4h");
                feed(&mut one_by_one, "\x1b[4l");
                feed(&mut one_by_one, &letter.to_string());
            }
        }
    }

    for row in 0..5 {
        assert_eq!(
            whole.grid().whole_row(row),
            one_by_one.grid().whole_row(row),
            "row {row}"
        );
    }

    assert_eq!(whole.cursor(), one_by_one.cursor());
}
