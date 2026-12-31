use std::time::{Duration, Instant};

use vibeterm_vt::{
    By, Copying, Edge, Match, Point, Reason, Scroll, SearchOptions, Searching, Terminal, View,
    WhatToCopy,
};

use crate::{CELL, fed, feed, sized};

fn seen(terminal: &mut Terminal, view: &mut View) -> Vec<usize> {
    terminal.look(view, None);
    view.rows
        .iter()
        .enumerate()
        .filter(|(_, row)| row.has_changed)
        .map(|(place, _)| place)
        .collect()
}

fn point(terminal: &Terminal, row: u64, column: u16) -> Point {
    Point {
        line: terminal.first_line_seen() + row,
        column,
        is_past_the_middle: false,
    }
}

fn selected(terminal: &mut Terminal, by: By, from: (u64, u16), to: (u64, u16)) -> String {
    let start = point(terminal, from.0, from.1);
    let end = point(terminal, to.0, to.1);

    terminal.select(by, start);
    terminal.select_to(end);
    terminal.selected_text().unwrap_or_default()
}

#[test]
fn only_the_rows_that_changed_are_looked_at_again() {
    let mut terminal = fed(8, 4, "one\r\ntwo");

    let mut view = View::new(terminal.size(), CELL);

    assert_eq!(seen(&mut terminal, &mut view), [0, 1, 2, 3]);
    assert_eq!(seen(&mut terminal, &mut view), []);

    feed(&mut terminal, "x");

    assert_eq!(seen(&mut terminal, &mut view), [1]);
    assert_eq!(view.rows[1].row.text_in(0..4), "twox");

    let start = point(&terminal, 0, 0);

    terminal.select(By::Word, start);

    assert_eq!(seen(&mut terminal, &mut view), [0]);
    assert_eq!(view.rows[0].highlights[0].reason, Reason::Selected);

    terminal.select_nothing();

    assert_eq!(seen(&mut terminal, &mut view), [0]);
}

#[test]
fn what_is_read_back_does_not_move_while_more_is_written() {
    let mut terminal = fed(8, 2, "a\r\nb\r\nc\r\nd");

    terminal.scroll(Scroll::Up(1));

    let before = terminal.text_seen();

    assert_eq!(before, ["b", "c"]);

    feed(&mut terminal, "\r\ne\r\nf\r\ng");

    assert_eq!(terminal.text_seen(), before);

    let mut view = View::new(terminal.size(), CELL);

    terminal.look(&mut view, None);

    assert_eq!(view.rows[0].row.text_in(0..1), "b");
    assert!(view.cursor.is_none());

    terminal.scroll(Scroll::ToTheBottom);

    assert_eq!(terminal.text_seen(), ["f", "g"]);
}

#[test]
fn a_row_changed_and_then_scrolled_away_is_seen_as_it_became() {
    let mut terminal = fed(8, 2, "a\r\nb\r\nc");

    let mut view = View::new(terminal.size(), CELL);

    terminal.scroll(Scroll::Up(1));
    terminal.look(&mut view, None);
    feed(&mut terminal, "\x1b[1;1HB\x1b[2;1H\r\nd");
    terminal.look(&mut view, None);

    assert_eq!(view.rows[1].row.text_in(0..1), "B");
}

#[test]
fn text_is_selected_by_letter_word_line_and_block() {
    let mut terminal = fed(10, 4, "cargo run --all\r\nls ~/a-b (x)");

    assert_eq!(terminal.text_seen()[0], "cargo run");
    assert_eq!(selected(&mut terminal, By::Letter, (0, 1), (0, 4)), "arg");
    assert_eq!(selected(&mut terminal, By::Letter, (0, 4), (0, 1)), "arg");
    assert_eq!(
        selected(&mut terminal, By::Letter, (0, 6), (2, 2)),
        "run --all\nls"
    );
    assert_eq!(selected(&mut terminal, By::Word, (2, 4), (2, 4)), "~/a-b");
    assert_eq!(selected(&mut terminal, By::Word, (2, 9), (3, 0)), "(x");
    assert_eq!(
        selected(&mut terminal, By::Line, (0, 6), (0, 6)),
        "cargo run --all"
    );
    assert_eq!(selected(&mut terminal, By::Block, (0, 1), (1, 3)), "ar\n-a");
}

#[test]
fn a_selection_stays_on_its_text_as_the_screen_scrolls() {
    let mut terminal = fed(8, 2, "one\r\ntwo");

    assert_eq!(selected(&mut terminal, By::Word, (1, 1), (1, 1)), "two");

    feed(&mut terminal, "\r\nthree\r\nfour");

    assert_eq!(terminal.selected_text().as_deref(), Some("two"));

    feed(&mut terminal, "\x1b[3J");

    assert_eq!(terminal.selected_text(), None);
}

#[test]
fn a_search_finds_text_over_wrapped_rows_and_goes_to_it() {
    let mut terminal = fed(6, 3, "xxNeedle\r\n\r\n\r\n\r\nneedle\r\nend");

    assert_eq!(terminal.search("needle"), 2);
    assert_eq!(terminal.next_match(false), 0);
    assert_eq!(terminal.text_seen()[0], "xxNeed");
    assert_eq!(terminal.search("Needle"), 1);
    assert_eq!(terminal.search("nothing"), 0);
}

fn search_by_pieces(terminal: &mut Terminal, wanted: &str, piece: usize) -> Vec<Match> {
    let mut searching = Searching::new(wanted);

    while terminal.search_up_to(&mut searching, piece) {}

    let count = terminal.take_matches(searching);

    assert_eq!(count, terminal.matches().len());
    terminal.matches().to_vec()
}

#[test]
fn a_search_in_pieces_of_any_size_finds_what_one_piece_finds() {
    const LETTERS: [char; 8] = ['a', 'b', 'A', 'B', '漢', '字', ' ', 'c'];

    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;

    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };

    for _ in 0..8 {
        let mut text = String::new();

        for _ in 0..350 {
            if next().is_multiple_of(19) {
                text.push_str("\r\n");
            } else {
                text.push(LETTERS[(next() as usize) % LETTERS.len()]);
            }
        }

        let mut terminal = fed(7, 4, &text);

        for wanted in ["a", "aa", "ab", "Ab", "漢a", "a漢", "漢ab", "aaa"] {
            let expected_count = terminal.search(wanted);
            let expected = terminal.matches().to_vec();

            assert_eq!(expected_count, expected.len());

            for piece in [1, 2, 3, 5, 7, 11, 17, 32, 64] {
                assert_eq!(
                    search_by_pieces(&mut terminal, wanted, piece),
                    expected,
                    "wanted {wanted:?} in pieces of {piece}"
                );
            }
        }
    }
}

fn everything_copied(terminal: &Terminal) -> String {
    terminal
        .copy_a_piece(&mut Copying::new(WhatToCopy::Scrollback))
        .text
}

#[test]
fn what_scrolled_off_is_found_and_copied_as_what_is_on_screen() {
    const LINES: [&str; 9] = [
        "ab cd",
        "",
        "AB   ",
        "abcdefghijkl",
        "a\x1b[31mb\x1b[m ab",
        "ab漢字ab漢",
        "e\u{301}ab",
        "abcdef  \x1b[2K",
        "      ab",
    ];

    let text: String = (0..60)
        .map(|place| format!("{}\r\n", LINES[place * 7 % LINES.len()]))
        .collect();
    let mut on_screen = fed(7, 200, &text);
    let mut scrolled_off = fed(7, 2, &text);

    for (wanted, is_regex) in [
        ("ab", false),
        ("Ab", false),
        ("gh", false),
        ("e\u{301}", false),
        (r"b\w+", true),
        ("b *", true),
    ] {
        let options = SearchOptions {
            is_regex,
            ..SearchOptions::default()
        };

        let found = on_screen.search_with(wanted, options);

        assert!(wanted == "Ab" || found > Some(0), "{wanted}");
        assert_eq!(scrolled_off.search_with(wanted, options), found, "{wanted}");
        assert_eq!(scrolled_off.matches(), on_screen.matches(), "{wanted}");
    }

    assert_eq!(
        everything_copied(&scrolled_off),
        everything_copied(&on_screen)
    );
}

#[test]
fn every_letter_and_the_cursor_keep_their_place_in_the_text_over_any_widths() {
    const LETTERS: [&str; 9] = [
        "a",
        "b",
        "漢",
        "字",
        " c",
        "e\u{301}",
        "\r\n",
        "d",
        "\x1b[7mz\x1b[m",
    ];

    let mut state: u64 = 0x2545_f491_4f6c_dd1d;

    let mut below = |most: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize % most
    };

    for _ in 0..60 {
        let text: String = (0..120).map(|_| LETTERS[below(LETTERS.len())]).collect();
        let mut terminal = fed(9, 4, &format!("{text}|"));

        let whole = everything_copied(&terminal);

        for _ in 0..6 {
            let size = sized(2 + below(20) as u16, 1 + below(9) as u16);

            terminal.resize(size, CELL);

            assert_eq!(everything_copied(&terminal), whole, "{size:?}");
        }

        feed(&mut terminal, "$");

        assert_eq!(everything_copied(&terminal), whole.replace('|', "|$"));
    }
}

#[test]
fn a_match_over_a_cut_in_a_long_wrapped_line_is_found_without_overlap() {
    let long = format!("{}0123456789abcdef{}", "a".repeat(31), "b".repeat(25));
    let mut terminal = fed(4, 3, &long);

    for wanted in ["aa", "aaa", "0123456789abcdef", "a0123456"] {
        terminal.search(wanted);

        let expected = terminal.matches().to_vec();

        assert!(!expected.is_empty(), "{wanted}");

        for piece in [1, 4, 8, 12] {
            let found = search_by_pieces(&mut terminal, wanted, piece);

            assert_eq!(found, expected, "wanted {wanted:?} in pieces of {piece}");
            assert!(found.windows(2).all(|pair| pair[0].to <= pair[1].from));
        }
    }
}

#[test]
fn a_search_ends_where_the_screen_did_when_it_began_and_drops_the_lines_gone_since() {
    let mut terminal = Terminal::new(
        vibeterm_vt::Settings {
            size: sized(8, 3),
            cell: CELL,
            scrollback_lines: 6,
            cursor: vibeterm_vt::CursorShape::Block,
            cursor_blinks: false,
        },
        vibeterm_vt::Colours::default(),
    );

    feed(&mut terminal, "needle1\r\nx\r\nx\r\nneedle2\r\nx\r\nx");

    let mut searching = Searching::new("needle");

    assert!(terminal.search_up_to(&mut searching, 8));

    feed(&mut terminal, "\r\ny\r\ny\r\ny\r\ny\r\nneedle3");

    while terminal.search_up_to(&mut searching, 8) {}

    terminal.take_matches(searching);

    let got: Vec<u64> = terminal
        .matches()
        .iter()
        .map(|found| found.from.line)
        .collect();

    assert_eq!(got, [3]);
    assert_eq!(terminal.search("needle"), 2);
}

#[test]
fn a_search_ends_though_lines_come_faster_than_it_reads() {
    const MOST_PIECES: usize = 100;

    let mut terminal = fed(8, 3, &["needle"; 20].join("\r\n"));
    let mut searching = Searching::new("needle");
    let mut pieces = 0;

    while terminal.search_up_to(&mut searching, 8) {
        feed(&mut terminal, "\r\nneedle\r\nneedle\r\nneedle");
        pieces += 1;

        assert!(pieces < MOST_PIECES);
    }

    assert_eq!(terminal.take_matches(searching), 20);
}

#[test]
fn a_resize_or_clear_between_pieces_starts_the_search_again() {
    let mut terminal = fed(6, 3, "xxNeedle\r\nmid\r\nneedle\r\nend\r\nmore\r\nlast");

    let mut searching = Searching::new("needle");

    assert!(terminal.search_up_to(&mut searching, 6));

    terminal.resize(sized(10, 3), CELL);

    while terminal.search_up_to(&mut searching, 6) {}

    terminal.take_matches(searching);

    let resized = terminal.matches().to_vec();

    terminal.search("needle");

    assert_eq!(resized, terminal.matches());
    assert_eq!(resized.len(), 2);

    let mut searching = Searching::new("needle");

    assert!(terminal.search_up_to(&mut searching, 10));

    feed(&mut terminal, "\x1b[?1049hneedle on alt");

    while terminal.search_up_to(&mut searching, 10) {}

    terminal.take_matches(searching);

    let on_alt = terminal.matches().to_vec();

    terminal.search("needle");

    assert_eq!(on_alt, terminal.matches());
    assert_eq!(on_alt.len(), 1);

    feed(&mut terminal, "\x1b[?1049l");

    let mut searching = Searching::new("needle");

    assert!(terminal.search_up_to(&mut searching, 10));

    terminal.forget_the_scrollback();

    while terminal.search_up_to(&mut searching, 10) {}

    terminal.take_matches(searching);

    let cleared = terminal.matches().to_vec();

    terminal.search("needle");

    assert_eq!(cleared, terminal.matches());
}

fn search_with_by_pieces(
    terminal: &mut Terminal,
    wanted: &str,
    options: SearchOptions,
    piece: usize,
) -> Option<Vec<Match>> {
    let mut searching = Searching::with(wanted, options);

    if !searching.is_valid() {
        terminal.stop_searching();
        return None;
    }

    while terminal.search_up_to(&mut searching, piece) {}

    let count = terminal.take_matches(searching);

    assert_eq!(count, terminal.matches().len());
    Some(terminal.matches().to_vec())
}

#[test]
fn case_and_whole_words_hold_across_wraps_and_edges_of_a_line() {
    let mut terminal = fed(6, 5, "cat\r\ncat_1 cat2\r\nmycat cat\r\nxxCat");

    let case = SearchOptions {
        minds_case: true,
        ..SearchOptions::default()
    };

    assert_eq!(terminal.search_with("cat", case), Some(5));
    assert_eq!(terminal.search_with("Cat", case), Some(1));

    let words = SearchOptions {
        whole_words: true,
        ..SearchOptions::default()
    };

    assert_eq!(terminal.search_with("cat", words), Some(2));

    let expected = terminal.matches().to_vec();

    for piece in [1, 2, 3, 5, 6, 12] {
        assert_eq!(
            search_with_by_pieces(&mut terminal, "cat", words, piece),
            Some(expected.clone()),
            "piece {piece}"
        );
    }

    let mut wrapped = fed(4, 4, "xxcat\r\ncatyy\r\n  cat");

    assert_eq!(wrapped.search_with("cat", words), Some(1));
    assert_eq!(wrapped.matches()[0].from, Edge { line: 4, column: 2 });
    assert_eq!(wrapped.matches()[0].to, Edge { line: 5, column: 1 });

    for piece in [1, 2, 3, 4, 8] {
        assert_eq!(
            search_with_by_pieces(&mut wrapped, "cat", words, piece),
            Some(wrapped.matches().to_vec()),
            "wrapped piece {piece}"
        );
    }
}

#[test]
fn a_regex_matches_over_wraps_wide_and_combined_letters_and_respects_case_escapes() {
    let mut terminal = fed(6, 4, "ab\u{0301}漢xy\r\nFoo bar\r\nfoo BAR");
    let regex = SearchOptions {
        is_regex: true,
        ..SearchOptions::default()
    };

    assert_eq!(terminal.search_with("b\u{0301}漢x", regex), Some(1));
    assert_eq!(
        terminal.matches(),
        &[Match {
            from: Edge { line: 0, column: 1 },
            to: Edge { line: 0, column: 5 },
        }]
    );

    assert_eq!(terminal.search_with(r"\S+", regex), Some(5));
    assert_eq!(terminal.search_with("foo", regex), Some(2));
    assert_eq!(terminal.search_with("Foo", regex), Some(1));

    let regex_case = SearchOptions {
        minds_case: true,
        is_regex: true,
        ..SearchOptions::default()
    };

    assert_eq!(terminal.search_with("foo", regex_case), Some(1));

    let regex_words = SearchOptions {
        whole_words: true,
        is_regex: true,
        ..SearchOptions::default()
    };
    let mut words = fed(5, 4, "foobar foo\r\n_foo foo_ foo");

    assert_eq!(words.search_with("foo", regex_words), Some(2));

    let expected = words.matches().to_vec();

    for piece in [1, 2, 3, 5, 10] {
        assert_eq!(
            search_with_by_pieces(&mut words, "foo", regex_words, piece),
            Some(expected.clone()),
            "regex words piece {piece}"
        );
    }
}

#[test]
fn plain_text_search_finds_letters_with_joined_marks_as_regex_does() {
    let mut terminal = fed(6, 4, "ae\u{0301}漢xy\r\ncafe\u{0301} E\u{0301}\r\ne");
    let regex = SearchOptions {
        is_regex: true,
        ..SearchOptions::default()
    };

    for (wanted, expected_count) in [
        ("e\u{0301}", 3),
        ("E\u{0301}", 1),
        ("e\u{0301}漢x", 1),
        ("e", 4),
        ("e漢", 0),
    ] {
        assert_eq!(terminal.search(wanted), expected_count, "{wanted:?}");

        let plain_matches = terminal.matches().to_vec();

        assert_eq!(
            terminal.search_with(wanted, regex),
            Some(expected_count),
            "regex {wanted:?}"
        );
        assert_eq!(plain_matches, terminal.matches(), "{wanted:?}");

        for piece in [1, 2, 3, 5, 7] {
            assert_eq!(
                search_by_pieces(&mut terminal, wanted, piece),
                plain_matches,
                "{wanted:?} piece {piece}"
            );
        }
    }

    assert_eq!(terminal.search("e\u{0301}漢x"), 1);
    assert_eq!(
        terminal.matches(),
        &[Match {
            from: Edge { line: 0, column: 1 },
            to: Edge { line: 0, column: 5 },
        }]
    );
}

#[test]
fn a_regex_in_pieces_of_any_size_finds_what_one_piece_finds_and_skips_empty_matches() {
    let mut terminal = fed(5, 4, "aa123bb\r\ncc45dd\r\n漢e6f");
    let regex = SearchOptions {
        is_regex: true,
        ..SearchOptions::default()
    };

    for pattern in [r"[a-z]+\d+", r"a*", r"^", r"$", r"a?", r"漢.6"] {
        let expected_count = terminal.search_with(pattern, regex).unwrap();
        let expected = terminal.matches().to_vec();

        assert_eq!(expected_count, expected.len());
        assert!(expected.iter().all(|found| found.from < found.to));

        for piece in [1, 2, 3, 5, 7, 13] {
            assert_eq!(
                search_with_by_pieces(&mut terminal, pattern, regex, piece),
                Some(expected.clone()),
                "pattern {pattern:?} piece {piece}"
            );
        }
    }

    assert_eq!(terminal.search_with("^", regex), Some(0));
    assert_eq!(terminal.search_with("a*", regex), Some(1));
}

#[test]
fn an_invalid_or_oversized_regex_clears_matches_and_reports_invalid() {
    let mut terminal = fed(20, 3, "alpha beta");
    let regex = SearchOptions {
        is_regex: true,
        ..SearchOptions::default()
    };

    assert_eq!(terminal.search_with("alpha", regex), Some(1));
    assert_eq!(terminal.search_with("[unclosed", regex), None);
    assert!(terminal.matches().is_empty());

    assert_eq!(terminal.search_with("beta", regex), Some(1));
    assert_eq!(terminal.search_with("a{100000}", regex), None);
    assert!(terminal.matches().is_empty());
}

#[test]
fn a_regex_cuts_an_endless_wrapped_line_while_plain_text_does_not() {
    let columns: u16 = 64;
    let rows_needed = 1100;

    let mut terminal = Terminal::new(
        vibeterm_vt::Settings {
            size: sized(columns, 4),
            cell: CELL,
            scrollback_lines: rows_needed + 20,
            cursor: vibeterm_vt::CursorShape::Block,
            cursor_blinks: false,
        },
        vibeterm_vt::Colours::default(),
    );

    let line = format!("{}needle\r\nafter", "x".repeat(66_000));

    feed(&mut terminal, &line);

    let regex = SearchOptions {
        is_regex: true,
        ..SearchOptions::default()
    };

    assert_eq!(terminal.search_with("needle", regex), Some(0));
    assert_eq!(terminal.search_with("after", regex), Some(1));
    assert_eq!(terminal.search("needle"), 1);
}

#[test]
fn an_address_in_the_text_is_a_link_without_what_ends_the_sentence() {
    let mut terminal = fed(
        20,
        3,
        "(see https://a.org/x_(y)). \x1b]8;;https://b.org\x07here\x1b]8;;\x07",
    );

    let top = terminal.first_line_seen();
    let link = |terminal: &Terminal, row: u64, column| {
        terminal.link_at(top + row, column).map(|link| link.address)
    };

    assert_eq!(
        link(&terminal, 0, 8).as_deref(),
        Some("https://a.org/x_(y)")
    );
    assert_eq!(
        link(&terminal, 1, 1).as_deref(),
        Some("https://a.org/x_(y)")
    );
    assert_eq!(link(&terminal, 0, 2), None);
    assert_eq!(link(&terminal, 1, 8).as_deref(), Some("https://b.org"));

    let linked = terminal.link_at(top + 1, 8);
    let mut view = View::new(terminal.size(), CELL);

    terminal.look(&mut view, linked.as_ref());

    assert_eq!(view.rows[1].highlights[0].columns, 7..11);
}

fn numbered() -> Terminal {
    let lines: Vec<String> = (0..40).map(|line| line.to_string()).collect();

    fed(8, 4, &lines.join("\r\n"))
}

fn first_letters(view: &View) -> String {
    view.rows[0].row.text_in(0..2)
}

#[test]
fn a_scroll_glides_to_where_it_goes_and_then_rests() {
    let mut terminal = numbered();

    let mut view = View::new(terminal.size(), CELL);
    let start = Instant::now();

    view.glides_at = Some(start);
    terminal.look(&mut view, None);

    assert_eq!(
        (first_letters(&view).as_str(), view.is_moving),
        ("36", false)
    );

    terminal.scroll(Scroll::Up(3));

    let mut last = f32::MIN;

    for frame in 1..=60 {
        view.glides_at = Some(start + frame * Duration::from_millis(16));
        terminal.look(&mut view, None);

        assert!(view.lines_above >= last);
        assert_eq!(view.rows.len(), 4 + usize::from(view.shift > 0));

        last = view.lines_above;
    }

    assert_eq!((first_letters(&view).as_str(), view.shift), ("33", 0));
    assert!(!view.is_moving);
}

#[test]
fn what_is_typed_is_seen_at_once_however_far_the_screen_was_scrolled() {
    let mut terminal = numbered();

    let mut view = View::new(terminal.size(), CELL);

    view.glides_at = Some(Instant::now());
    terminal.scroll(Scroll::ToTheTop);
    terminal.look(&mut view, None);
    terminal.show_the_end();
    terminal.look(&mut view, None);

    assert_eq!((first_letters(&view).as_str(), view.shift), ("36", 0));
}

#[test]
fn output_at_the_end_never_glides() {
    let mut terminal = numbered();

    let mut view = View::new(terminal.size(), CELL);

    view.glides_at = Some(Instant::now());
    terminal.look(&mut view, None);
    feed(&mut terminal, "\r\na\r\nb");
    terminal.look(&mut view, None);

    assert_eq!(
        (first_letters(&view).as_str(), view.is_moving),
        ("38", false)
    );
}

#[test]
fn a_finger_moves_the_lines_by_less_than_one() {
    let mut terminal = numbered();

    let mut view = View::new(terminal.size(), CELL);

    terminal.scroll_finely(1.25);
    terminal.look(&mut view, None);

    assert_eq!((first_letters(&view).as_str(), view.shift), ("34", 15));
    assert_eq!(view.rows.len(), 5);
    assert_eq!(view.rows[4].row.text_in(0..2), "38");

    terminal.scroll_finely(-9.0);
    terminal.look(&mut view, None);

    assert_eq!((first_letters(&view).as_str(), view.shift), ("36", 0));
    assert!(!terminal.is_scrolled_back());
}

#[test]
fn a_flick_goes_on_ever_slower_and_rests_where_it_was_going() {
    let mut terminal = numbered();

    let mut view = View::new(terminal.size(), CELL);
    let start = Instant::now();

    terminal.coast(40.0, start);

    let mut seen: Vec<f32> = Vec::new();

    for frame in 0..200 {
        view.glides_at = Some(start + frame * Duration::from_millis(16));
        terminal.look(&mut view, None);
        seen.push(view.lines_above);
    }

    let steps: Vec<f32> = seen.windows(2).map(|two| two[1] - two[0]).collect();

    assert_eq!(seen[0], 0.0);
    assert!(steps.iter().all(|step| *step >= 0.0));
    assert!(steps[1] > 0.5 && steps[1] > steps[20] && steps[20] > steps[40]);
    assert!((12.0..13.5).contains(&seen[199]), "{}", seen[199]);
    assert!(!view.is_moving);
}

#[test]
fn a_flick_ends_at_the_top_and_wherever_it_is_halted() {
    let mut terminal = numbered();

    let mut view = View::new(terminal.size(), CELL);
    let start = Instant::now();

    let mut at = |terminal: &mut Terminal, milliseconds: u64| {
        view.glides_at = Some(start + Duration::from_millis(milliseconds));
        terminal.look(&mut view, None);
        (view.lines_above, view.is_moving)
    };

    terminal.coast(60.0, start);

    let (halfway, is_moving) = at(&mut terminal, 160);

    assert!(is_moving && halfway > 5.0);

    terminal.halt(start + Duration::from_millis(160));

    let (halted, is_moving) = at(&mut terminal, 400);

    assert!((halted - halfway).abs() < 0.1 && !is_moving);

    terminal.coast(4000.0, start);

    let (top, is_moving) = at(&mut terminal, 200);

    assert_eq!(top, terminal.lines_kept() as f32);
    assert!(!is_moving);

    terminal.show_the_end();

    assert_eq!(at(&mut terminal, 210), (0.0, false));
}

#[test]
fn what_one_window_looked_at_is_whole_in_the_next_and_in_the_first_again() {
    let mut terminal = fed(8, 4, "one\r\ntwo");

    let mut first = View::new(terminal.size(), CELL);
    let mut second = View::new(terminal.size(), CELL);

    seen(&mut terminal, &mut first);
    seen(&mut terminal, &mut second);
    feed(&mut terminal, "x");

    assert_eq!(seen(&mut terminal, &mut first), [0, 1, 2, 3]);
    assert_eq!(seen(&mut terminal, &mut second), [0, 1, 2, 3]);
    assert_eq!(first.rows[1].row.text_in(0..4), "twox");
    assert_eq!(second.rows[1].row.text_in(0..4), "twox");
}

#[test]
fn a_line_that_fills_the_last_row_below_the_region_is_whole() {
    let mut terminal = fed(10, 4, "\x1b[1;3r\x1b[4;1Habcdefghijkl");

    terminal.select(
        By::Word,
        Point {
            line: 3,
            column: 5,
            is_past_the_middle: false,
        },
    );

    assert_eq!(terminal.selected_text().as_deref(), Some("klcdefghij"));
}

#[test]
fn what_ends_a_word_follows_the_setting_and_always_includes_white_space() {
    let mut terminal = fed(40, 2, "foo/bar-baz (qux)\tword");

    assert_eq!(
        selected(&mut terminal, By::Word, (0, 1), (0, 1)),
        "foo/bar-baz"
    );
    assert_eq!(selected(&mut terminal, By::Word, (0, 13), (0, 13)), "qux");

    terminal.break_words_at("-/");

    assert_eq!(selected(&mut terminal, By::Word, (0, 1), (0, 1)), "foo");
    assert_eq!(selected(&mut terminal, By::Word, (0, 5), (0, 5)), "bar");
    assert_eq!(selected(&mut terminal, By::Word, (0, 9), (0, 9)), "baz");
    assert_eq!(selected(&mut terminal, By::Word, (0, 13), (0, 13)), "(qux)");

    terminal.break_words_at("");

    assert_eq!(
        selected(&mut terminal, By::Word, (0, 1), (0, 1)),
        "foo/bar-baz"
    );
    assert_eq!(selected(&mut terminal, By::Word, (0, 13), (0, 13)), "(qux)");
    assert_eq!(selected(&mut terminal, By::Word, (0, 24), (0, 24)), "word");
}
