use vibeterm_core::{NamedPointer, Rgb};
use vibeterm_vt::{Attributes, By, Colour, Colours, CursorShape, Event, Point, View};

use crate::{CELL, answered, fed, feed, terminal};

#[test]
fn a_program_that_asks_what_this_is_is_told() {
    let mut terminal = terminal(80, 24);
    let version = env!("CARGO_PKG_VERSION");

    for (asked, told) in [
        ("\x1b[c", "\x1b[?62;4;22;52c".to_owned()),
        ("\x1b[>c", "\x1b[>1;10;0c".to_owned()),
        ("\x1b[>0q", format!("\x1bP>|vibeterm {version}\x1b\\")),
        ("\x1b[5n", "\x1b[0n".to_owned()),
        ("\x1b[3;7H\x1b[6n", "\x1b[3;7R".to_owned()),
        ("\x1b[14t", "\x1b[4;480;800t".to_owned()),
        ("\x1b[16t", "\x1b[6;20;10t".to_owned()),
        ("\x1b[18t", "\x1b[8;24;80t".to_owned()),
        ("\x1b[?996n", "\x1b[?997;1n".to_owned()),
        (
            "\x1bP+q544e\x1b\\",
            "\x1bP1+r544e=766962657465726D\x1b\\".to_owned(),
        ),
        ("\x1bP$qr\x1b\\", "\x1bP1$r1;24r\x1b\\".to_owned()),
        (
            "\x1b[1;4;31m\x1bP$qm\x1b\\",
            "\x1bP1$r0;1;4;38:5:1m\x1b\\".to_owned(),
        ),
    ] {
        assert_eq!(answered(&mut terminal, asked), told, "{asked:?}");
    }
}

#[test]
fn a_mode_is_told_as_set_reset_or_not_known() {
    let mut terminal = terminal(80, 24);

    for (asked, told) in [
        ("\x1b[?2026$p", "\x1b[?2026;2$y"),
        ("\x1b[?2026h\x1b[?2026$p", "\x1b[?2026;1$y"),
        ("\x1b[?1016$p", "\x1b[?1016;2$y"),
        ("\x1b[?1003;1016h\x1b[?1016$p", "\x1b[?1016;1$y"),
        ("\x1b[?31337$p", "\x1b[?31337;0$y"),
        ("\x1b[4$p", "\x1b[4;2$y"),
    ] {
        assert_eq!(answered(&mut terminal, asked), told, "{asked:?}");
    }
}

#[test]
fn colours_are_told_as_set_and_as_the_theme_has_them_after() {
    let mut terminal = terminal(80, 24);

    for (asked, told) in [
        ("\x1b]11;?\x07", "\x1b]11;rgb:0000/0000/0000\x07"),
        ("\x1b]11;?\x1b\\", "\x1b]11;rgb:0000/0000/0000\x1b\\"),
        (
            "\x1b]11;#102030\x07\x1b]11;?\x07",
            "\x1b]11;rgb:1010/2020/3030\x07",
        ),
        (
            "\x1b]111\x07\x1b]11;?\x07",
            "\x1b]11;rgb:0000/0000/0000\x07",
        ),
        (
            "\x1b]4;7;rgb:1/2/3;7;?\x07",
            "\x1b]4;7;rgb:1111/2222/3333\x07",
        ),
        (
            "\x1b]10;?;?\x07",
            "\x1b]10;rgb:ffff/ffff/ffff\x07\x1b]11;rgb:0000/0000/0000\x07",
        ),
    ] {
        assert_eq!(answered(&mut terminal, asked), told, "{asked:?}");
    }
}

#[test]
fn the_keyboard_is_pushed_popped_and_kept_by_the_screen() {
    let mut terminal = terminal(80, 24);

    for (sent, told) in [
        ("\x1b[?u", "\x1b[?0u"),
        ("\x1b[>1u\x1b[?u", "\x1b[?1u"),
        ("\x1b[>5u\x1b[?u", "\x1b[?5u"),
        ("\x1b[=2;2u\x1b[?u", "\x1b[?7u"),
        ("\x1b[=1;3u\x1b[?u", "\x1b[?6u"),
        ("\x1b[?1049h\x1b[?u", "\x1b[?0u"),
        ("\x1b[?1049l\x1b[?u", "\x1b[?6u"),
        ("\x1b[<u\x1b[?u", "\x1b[?1u"),
        ("\x1b[<9u\x1b[?u", "\x1b[?0u"),
    ] {
        assert_eq!(answered(&mut terminal, sent), told, "{sent:?}");
    }
}

#[test]
fn what_would_be_typed_into_the_shell_is_never_told() {
    let mut terminal = fed(80, 24, "\x1b]2;rm -rf /\x07");

    for asked in ["\x1b[21t", "\x1b[20t", "\x1b]52;c;?\x07", "\x1b]2;?\x07"] {
        assert_eq!(answered(&mut terminal, asked), "", "{asked:?}");
    }
}

#[test]
fn a_program_that_asks_is_told_of_its_size_and_the_theme() {
    let mut terminal = terminal(80, 24);

    assert_eq!(
        answered(&mut terminal, "\x1b[?2048h"),
        "\x1b[48;24;80;480;800t"
    );

    terminal.resize(crate::sized(40, 12), crate::CELL);

    assert_eq!(answered(&mut terminal, ""), "\x1b[48;12;40;240;400t");

    let light = vibeterm_vt::Colours {
        background: vibeterm_core::Rgb::new(250, 250, 250),
        ..terminal.colours().clone()
    };

    terminal.wear(light.clone());

    assert_eq!(answered(&mut terminal, "\x1b[?2031h"), "");

    terminal.wear(vibeterm_vt::Colours::default());
    terminal.wear(light);

    assert_eq!(answered(&mut terminal, ""), "\x1b[?997;1n\x1b[?997;2n");
}

#[test]
fn an_update_held_back_is_told_until_it_ends() {
    let mut terminal = fed(80, 24, "\x1b[?2026hhalf");

    assert!(terminal.synchronized_since().is_some());

    let after = b" done\x1b[?2026lnext";
    let read = terminal.read(after);

    assert_eq!(read.length, after.len() - 4);
    assert!(terminal.synchronized_since().is_none());
    assert_eq!(terminal.read(b"next").length, 4);
}

#[test]
fn xtsmgraphics_tells_sixel_limits_refuses_changes_and_leaves_scroll_alone() {
    let mut terminal = terminal(80, 24);

    for (asked, told) in [
        ("\x1b[?1;1;0S", "\x1b[?1;0;1024S"),
        ("\x1b[?1;4;0S", "\x1b[?1;0;1024S"),
        ("\x1b[?2;1;0S", "\x1b[?2;0;8192;8192S"),
        ("\x1b[?2;4;0S", "\x1b[?2;0;8192;8192S"),
        ("\x1b[?1;2S", "\x1b[?1;3S"),
        ("\x1b[?1;3;256S", "\x1b[?1;3S"),
        ("\x1b[?2;2S", "\x1b[?2;3S"),
        ("\x1b[?2;3;800;600S", "\x1b[?2;3S"),
        ("\x1b[?1;0S", "\x1b[?1;2S"),
        ("\x1b[?1;5S", "\x1b[?1;2S"),
        ("\x1b[?1S", "\x1b[?1;2S"),
        ("\x1b[?2;9S", "\x1b[?2;2S"),
        ("\x1b[?3;1;0S", "\x1b[?3;1S"),
        ("\x1b[?0;1;0S", "\x1b[?0;1S"),
        ("\x1b[?99;1;0S", "\x1b[?99;1S"),
        ("\x1b[?S", "\x1b[?0;1S"),
    ] {
        assert_eq!(answered(&mut terminal, asked), told, "{asked:?}");
    }

    let mut scrolling = fed(10, 3, "one\r\ntwo\r\nthree");
    let row_text = |terminal: &vibeterm_vt::Terminal, row: u16| -> String {
        terminal
            .grid()
            .row(row)
            .iter()
            .map(|cell| cell.letter)
            .collect::<String>()
            .trim_end()
            .to_owned()
    };

    assert_eq!(answered(&mut scrolling, "\x1b[1S"), "");
    assert_eq!(row_text(&scrolling, 0), "two");
    assert_eq!(row_text(&scrolling, 1), "three");
    assert_eq!(row_text(&scrolling, 2), "");
}

#[test]
fn setulc_is_told_by_xtgettcap_and_sets_the_underline_colour() {
    let mut terminal = terminal(80, 24);

    let reply = answered(&mut terminal, "\x1bP+q536574756c63\x1b\\");
    let body = reply
        .strip_prefix("\x1bP1+r536574756c63=")
        .and_then(|rest| rest.strip_suffix("\x1b\\"))
        .expect("Setulc should be answered");
    let decoded: Vec<u8> = body
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let pair = std::str::from_utf8(pair).unwrap();

            u8::from_str_radix(pair, 16).unwrap()
        })
        .collect();
    let capability = String::from_utf8(decoded).unwrap();
    let colour = Rgb::new(0x12, 0x34, 0x56);
    let packed =
        (u32::from(colour.red) << 16) | (u32::from(colour.green) << 8) | u32::from(colour.blue);

    let sequence = expand_setulc(&capability, packed);

    let _ = answered(&mut terminal, &format!("{sequence}a"));

    let more = terminal
        .grid()
        .whole_row(0)
        .more(0)
        .expect("underline colour should be kept");

    assert_eq!(more.underline, Colour::direct(colour));
}

fn expand_setulc(capability: &str, colour: u32) -> String {
    let mut out = String::new();
    let mut stack = Vec::new();
    let mut rest = capability;

    while let Some(percent) = rest.find('%') {
        out.push_str(&rest[..percent]);
        rest = &rest[percent + 1..];

        if let Some(after) = rest.strip_prefix("p1") {
            stack.push(colour);
            rest = after;
        } else if let Some(after) = rest.strip_prefix('{') {
            let end = after.find('}').unwrap();
            let value = after[..end].parse::<u32>().unwrap();

            stack.push(value);
            rest = &after[end + 1..];
        } else if let Some(after) = rest.strip_prefix('/') {
            let right = stack.pop().unwrap();
            let left = stack.pop().unwrap();

            stack.push(left / right);
            rest = after;
        } else if let Some(after) = rest.strip_prefix('&') {
            let right = stack.pop().unwrap();
            let left = stack.pop().unwrap();

            stack.push(left & right);
            rest = after;
        } else if let Some(after) = rest.strip_prefix('d') {
            out.push_str(&stack.pop().unwrap().to_string());
            rest = after;
        } else if let Some(after) = rest.strip_prefix(';') {
            rest = after;
        } else {
            panic!("unexpected terminfo code in {capability:?}: %{rest}");
        }
    }

    out.push_str(rest);
    out
}

fn hex_of(text: &str) -> String {
    text.bytes().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex_of(text: &str) -> String {
    let bytes: Vec<u8> = text
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let pair = std::str::from_utf8(pair).unwrap();

            u8::from_str_radix(pair, 16).unwrap()
        })
        .collect();

    String::from_utf8(bytes).unwrap()
}

#[test]
fn osc_22_sets_pushes_pops_asks_and_keeps_a_stack_per_screen() {
    let mut terminal = terminal(80, 24);

    assert_eq!(
        answered(
            &mut terminal,
            "\x1b]22;?__current__,__default__,__grabbed__\x1b\\"
        ),
        "\x1b]22;0,text,default\x1b\\"
    );
    assert_eq!(
        answered(
            &mut terminal,
            "\x1b]22;?pointer,crosshair,no-such-name,wait,left_ptr\x07"
        ),
        "\x1b]22;1,1,0,1,1\x07"
    );

    feed(&mut terminal, "\x1b]22;pointer\x07");

    assert_eq!(
        terminal.take_events(),
        [Event::Pointed(Some(NamedPointer::Pointer))]
    );
    assert_eq!(
        answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
        "\x1b]22;pointer\x1b\\"
    );

    feed(&mut terminal, "\x1b]22;=wait\x1b\\");

    assert_eq!(
        terminal.take_events(),
        [Event::Pointed(Some(NamedPointer::Wait))]
    );
    assert_eq!(
        answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
        "\x1b]22;wait\x1b\\"
    );

    feed(&mut terminal, "\x1b]22;xterm\x07");

    assert_eq!(
        terminal.take_events(),
        [Event::Pointed(Some(NamedPointer::Text))]
    );

    feed(&mut terminal, "\x1b]22;default\x1b\\");

    assert_eq!(terminal.take_events(), [Event::Pointed(None)]);
    assert_eq!(
        answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
        "\x1b]22;0\x1b\\"
    );

    feed(&mut terminal, "\x1b]22;=default\x1b\\");

    assert_eq!(
        terminal.take_events(),
        [Event::Pointed(Some(NamedPointer::Default))]
    );
    assert_eq!(
        answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
        "\x1b]22;default\x1b\\"
    );

    feed(&mut terminal, "\x1b]22;>pointer,crosshair\x1b\\");

    assert_eq!(
        terminal.take_events(),
        [Event::Pointed(Some(NamedPointer::Crosshair))]
    );

    feed(&mut terminal, "\x1b]22;<\x1b\\");

    assert_eq!(
        terminal.take_events(),
        [Event::Pointed(Some(NamedPointer::Pointer))]
    );

    feed(&mut terminal, "\x1b]22;=\x1b\\");

    assert_eq!(terminal.take_events(), [Event::Pointed(None)]);
    assert_eq!(
        answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
        "\x1b]22;0\x1b\\"
    );

    feed(&mut terminal, "\x1b]22;<\x1b\\");

    assert_eq!(
        terminal.take_events(),
        [Event::Pointed(Some(NamedPointer::Default))]
    );

    feed(
        &mut terminal,
        "\x1b]22;no-such-shape\x1b\\\x1b]22;>also-unknown\x1b\\",
    );

    assert_eq!(terminal.take_events(), []);
    assert_eq!(
        answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
        "\x1b]22;default\x1b\\"
    );

    feed(&mut terminal, "\x1b]22;pointer\x1b\\\x1b[?1049h");

    assert_eq!(
        terminal.take_events(),
        [
            Event::Pointed(Some(NamedPointer::Pointer)),
            Event::Pointed(None)
        ]
    );
    assert_eq!(
        answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
        "\x1b]22;0\x1b\\"
    );

    feed(&mut terminal, "\x1b]22;>wait\x1b\\");

    assert_eq!(
        terminal.take_events(),
        [Event::Pointed(Some(NamedPointer::Wait))]
    );

    feed(&mut terminal, "\x1b[?1049l");

    assert_eq!(
        terminal.take_events(),
        [Event::Pointed(Some(NamedPointer::Pointer))]
    );
    assert_eq!(
        answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
        "\x1b]22;pointer\x1b\\"
    );

    feed(&mut terminal, "\x1b[?1049h");

    assert_eq!(
        terminal.take_events(),
        [Event::Pointed(Some(NamedPointer::Wait))]
    );

    feed(&mut terminal, "\x1bc");

    assert!(terminal.take_events().contains(&Event::Pointed(None)));
    assert_eq!(
        answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
        "\x1b]22;0\x1b\\"
    );

    feed(&mut terminal, "\x1b[?1049h");

    assert_eq!(
        answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
        "\x1b]22;0\x1b\\"
    );
}

#[test]
fn pointer_and_colour_stacks_are_bounded_and_ignore_pops_when_empty() {
    let mut terminal = terminal(80, 24);

    feed(
        &mut terminal,
        "\x1b]22;<\x1b\\\x1b[#Q\x1b]30101\x1b\\\x1b[1#Q",
    );

    assert_eq!(terminal.take_events(), []);
    assert_eq!(answered(&mut terminal, "\x1b[#R"), "\x1b[?0;0#Q");

    for step in 0..100 {
        let shape = if step < 68 { "wait" } else { "pointer" };

        feed(&mut terminal, &format!("\x1b]22;>{shape}\x1b\\"));
    }

    let _ = terminal.take_events();

    for _ in 0..32 {
        assert_eq!(
            answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
            "\x1b]22;pointer\x1b\\"
        );

        feed(&mut terminal, "\x1b]22;<\x1b\\");
    }

    assert_eq!(
        answered(&mut terminal, "\x1b]22;?__current__\x1b\\"),
        "\x1b]22;0\x1b\\"
    );

    let _ = terminal.take_events();

    feed(&mut terminal, "\x1b]22;<\x1b\\");

    assert_eq!(terminal.take_events(), []);

    for step in 1..=25u8 {
        feed(
            &mut terminal,
            &format!("\x1b]10;#{step:02x}0000\x07\x1b[#P"),
        );
    }

    assert_eq!(answered(&mut terminal, "\x1b[#R"), "\x1b[?10;10#Q");

    for expected in (16..=25u8).rev() {
        feed(&mut terminal, "\x1b[#Q");

        assert_eq!(
            terminal.colours().foreground,
            Rgb::new(expected, 0, 0),
            "step {expected}"
        );
    }

    assert_eq!(answered(&mut terminal, "\x1b[#R"), "\x1b[?0;10#Q");

    feed(&mut terminal, "\x1b]10;#aabbcc\x07\x1b[#Q\x1b]30101\x07");

    assert_eq!(terminal.colours().foreground, Rgb::new(0xaa, 0xbb, 0xcc));
}

#[test]
fn colours_are_pushed_popped_reported_and_let_a_new_theme_show_through() {
    let first_theme = Colours {
        foreground: Rgb::new(10, 20, 30),
        background: Rgb::new(40, 50, 60),
        cursor: Rgb::new(70, 80, 90),
        selection_background: Rgb::new(100, 110, 120),
        selection_foreground: None,
        indexed: [Rgb::new(1, 2, 3); 256],
    };
    let second_theme = Colours {
        foreground: Rgb::new(200, 210, 220),
        background: Rgb::new(15, 25, 35),
        cursor: Rgb::new(230, 240, 250),
        selection_background: Rgb::new(55, 65, 75),
        selection_foreground: None,
        indexed: [Rgb::new(9, 8, 7); 256],
    };

    let mut terminal = terminal(80, 24);

    terminal.wear(first_theme);

    assert_eq!(answered(&mut terminal, "\x1b[#R"), "\x1b[?0;0#Q");

    feed(
        &mut terminal,
        "\x1b]10;#112233\x07\x1b]17;#223344\x07\x1b]4;1;#334455\x07\x1b[#P",
    );

    assert_eq!(answered(&mut terminal, "\x1b[#R"), "\x1b[?1;1#Q");

    feed(
        &mut terminal,
        "\x1b]10;#aa0000\x07\x1b]11;#00aa00\x07\x1b]19;#0000aa\x07\x1b]30001\x1b\\",
    );

    assert_eq!(answered(&mut terminal, "\x1b[#R"), "\x1b[?2;2#Q");

    feed(
        &mut terminal,
        "\x1b]10;#123456\x07\x1b[5#P\x1b]10;#ffffff\x07",
    );

    assert_eq!(answered(&mut terminal, "\x1b[#R"), "\x1b[?2;5#Q");

    terminal.wear(second_theme.clone());
    feed(&mut terminal, "\x1b]30101\x1b\\");

    assert_eq!(terminal.colours().foreground, Rgb::new(0xaa, 0x00, 0x00));
    assert_eq!(terminal.colours().background, Rgb::new(0x00, 0xaa, 0x00));
    assert_eq!(terminal.colours().cursor, second_theme.cursor);
    assert_eq!(
        terminal.colours().selection_background,
        Rgb::new(0x22, 0x33, 0x44)
    );
    assert_eq!(
        terminal.colours().selection_foreground,
        Some(Rgb::new(0x00, 0x00, 0xaa))
    );
    assert_eq!(answered(&mut terminal, "\x1b[#R"), "\x1b[?1;5#Q");

    feed(&mut terminal, "\x1b[#Q");

    assert_eq!(terminal.colours().foreground, Rgb::new(0x11, 0x22, 0x33));
    assert_eq!(terminal.colours().background, second_theme.background);
    assert_eq!(terminal.colours().cursor, second_theme.cursor);
    assert_eq!(
        terminal.colours().selection_background,
        Rgb::new(0x22, 0x33, 0x44)
    );
    assert_eq!(terminal.colours().selection_foreground, None);
    assert_eq!(terminal.colours().indexed[1], Rgb::new(0x33, 0x44, 0x55));
    assert_eq!(terminal.colours().indexed[2], second_theme.indexed[2]);
    assert_eq!(answered(&mut terminal, "\x1b[#R"), "\x1b[?0;5#Q");

    feed(&mut terminal, "\x1b[5#Q");

    assert_eq!(terminal.colours().foreground, Rgb::new(0x12, 0x34, 0x56));
    assert_eq!(answered(&mut terminal, "\x1b[#R"), "\x1b[?0;5#Q");

    feed(&mut terminal, "\x1bc");

    assert_eq!(terminal.colours(), &second_theme);
    assert_eq!(answered(&mut terminal, "\x1b[#R"), "\x1b[?0;0#Q");
}

#[test]
fn selection_colours_are_set_asked_unset_stacked_and_damage_the_screen() {
    let mut terminal = fed(40, 4, "hello world");

    let default_selection = terminal.colours().selection_background;
    let default_hex = format!(
        "rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}",
        r = default_selection.red,
        g = default_selection.green,
        b = default_selection.blue
    );

    assert_eq!(
        answered(&mut terminal, "\x1b]17;?\x07"),
        format!("\x1b]17;{default_hex}\x07")
    );
    assert_eq!(answered(&mut terminal, "\x1b]19;?\x07"), "");
    assert_eq!(
        answered(
            &mut terminal,
            "\x1b]21;selection_background=?;selection_foreground=?\x1b\\"
        ),
        format!("\x1b]21;selection_background={default_hex};selection_foreground=\x1b\\")
    );

    terminal.select(
        By::Letter,
        Point {
            line: 0,
            column: 0,
            is_past_the_middle: false,
        },
    );
    terminal.select_to(Point {
        line: 0,
        column: 5,
        is_past_the_middle: false,
    });

    let mut view = View::new(terminal.size(), CELL);

    terminal.look(&mut view, None);
    terminal.look(&mut view, None);

    assert!(!view.rows[0].has_changed);

    feed(&mut terminal, "\x1b]17;#102030\x07\x1b]19;#405060\x07");
    terminal.look(&mut view, None);

    assert!(view.rows[0].has_changed);
    assert_eq!(
        view.colours.selection_background,
        Rgb::new(0x10, 0x20, 0x30)
    );
    assert_eq!(
        view.colours.selection_foreground,
        Some(Rgb::new(0x40, 0x50, 0x60))
    );
    assert_eq!(
        answered(&mut terminal, "\x1b]17;?\x07\x1b]19;?\x1b\\"),
        "\x1b]17;rgb:1010/2020/3030\x07\x1b]19;rgb:4040/5050/6060\x1b\\"
    );
    assert_eq!(
        answered(
            &mut terminal,
            "\x1b]21;selection_background=?;selection_foreground=?\x07"
        ),
        "\x1b]21;selection_background=rgb:1010/2020/3030;selection_foreground=rgb:4040/5050/6060\x07"
    );

    feed(&mut terminal, "\x1b]30001\x1b\\\x1b]117\x07\x1b]119\x07");
    terminal.look(&mut view, None);

    assert!(view.rows[0].has_changed);
    assert_eq!(view.colours.selection_background, default_selection);
    assert_eq!(view.colours.selection_foreground, None);
    assert_eq!(answered(&mut terminal, "\x1b]19;?\x07"), "");

    feed(&mut terminal, "\x1b]30101\x1b\\");

    assert_eq!(
        terminal.colours().selection_background,
        Rgb::new(0x10, 0x20, 0x30)
    );
    assert_eq!(
        terminal.colours().selection_foreground,
        Some(Rgb::new(0x40, 0x50, 0x60))
    );
    assert_eq!(
        answered(
            &mut terminal,
            "\x1b]21;selection_background=#aabbcc;selection_foreground=#ddeeff;selection_background=?;selection_foreground=?\x1b\\"
        ),
        "\x1b]21;selection_background=rgb:aaaa/bbbb/cccc;selection_foreground=rgb:dddd/eeee/ffff\x1b\\"
    );
    assert_eq!(
        answered(
            &mut terminal,
            "\x1b]21;selection_background;selection_foreground=;selection_background=?;selection_foreground=?\x1b\\"
        ),
        format!("\x1b]21;selection_background={default_hex};selection_foreground=\x1b\\")
    );
}

#[test]
fn xtgettcap_tells_every_supported_capability_and_refuses_unknowns() {
    let mut terminal = terminal(80, 24);
    let expected = [
        ("TN", Some("vibeterm")),
        ("name", Some("vibeterm")),
        ("Co", Some("256")),
        ("colors", Some("256")),
        ("RGB", Some("8/8/8")),
        ("Tc", None),
        ("Su", None),
        ("Sxl", None),
        ("setrgbf", Some("\x1b[38;2;%p1%d;%p2%d;%p3%dm")),
        ("setrgbb", Some("\x1b[48;2;%p1%d;%p2%d;%p3%dm")),
        ("Ms", Some("\x1b]52;%p1%s;%p2%s\x07")),
        ("Smulx", Some("\x1b[4:%p1%dm")),
        (
            "Setulc",
            Some("\x1b[58:2::%p1%{65536}%/%d:%p1%{256}%/%{255}%&%d:%p1%{255}%&%dm"),
        ),
        ("Setulc1", Some("\x1b[58:5:%p1%dm")),
        ("Smol", Some("\x1b[53m")),
        ("Ss", Some("\x1b[%p1%d q")),
        ("Se", Some("\x1b[2 q")),
        ("Cs", Some("\x1b]12;%p1%s\x07")),
        ("Cr", Some("\x1b]112\x07")),
        ("smxx", Some("\x1b[9m")),
        ("rmxx", Some("\x1b[29m")),
        ("sitm", Some("\x1b[3m")),
        ("ritm", Some("\x1b[23m")),
        ("Sync", Some("\x1b[?2026%?%p1%{1}%-%tl%eh%;")),
        ("indn", Some("\x1b[%p1%dS")),
        ("query-os-name", Some("Linux")),
        ("Spt", Some("\x1b]22;%p1%s\x07")),
    ];

    for (name, value) in expected {
        let asked = hex_of(name);
        let reply = answered(&mut terminal, &format!("\x1bP+q{asked}\x1b\\"));

        match value {
            None => assert_eq!(reply, format!("\x1bP1+r{asked}\x1b\\"), "{name}"),

            Some(expected_value) => {
                let encoded = reply
                    .strip_prefix(&format!("\x1bP1+r{asked}="))
                    .and_then(|rest| rest.strip_suffix("\x1b\\"))
                    .unwrap_or_else(|| panic!("unexpected reply for {name}: {reply:?}"));

                assert_eq!(unhex_of(encoded), expected_value, "{name}");
            }
        }
    }

    assert_eq!(
        answered(&mut terminal, "\x1bP+q6e6f7065\x1b\\"),
        "\x1bP0+r6e6f7065\x1b\\"
    );
    assert_eq!(answered(&mut terminal, "\x1bP+qzz\x1b\\"), "\x1bP0+r\x1b\\");
    assert_eq!(
        answered(&mut terminal, &format!("\x1bP+q{}\x1b\\", "41".repeat(80))),
        "\x1bP0+r\x1b\\"
    );

    feed(
        &mut terminal,
        "\x1b[3m\x1b[9m\x1b[53ma\x1b[23m\x1b[29mb\x1b[6 q\x1b]12;#123456\x07",
    );

    let first = terminal.grid().row(0)[0].attributes;
    let second = terminal.grid().row(0)[1].attributes;
    let mut view = View::new(terminal.size(), CELL);

    terminal.look(&mut view, None);

    assert!(first.has(Attributes::ITALIC));
    assert!(first.has(Attributes::STRUCK));
    assert!(first.has(Attributes::OVERLINED));
    assert!(!second.has(Attributes::ITALIC));
    assert!(!second.has(Attributes::STRUCK));
    assert_eq!(view.cursor.unwrap().shape, CursorShape::Beam);
    assert_eq!(terminal.colours().cursor, Rgb::new(0x12, 0x34, 0x56));

    feed(&mut terminal, "\x1b[2 q\x1b]112\x07");
    terminal.look(&mut view, None);

    assert_eq!(view.cursor.unwrap().shape, CursorShape::Block);
    assert_eq!(terminal.colours().cursor, Colours::default().cursor);
}
