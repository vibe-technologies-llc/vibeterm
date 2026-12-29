use vibeterm_core::Rgb;
use vibeterm_vt::Colour;

use crate::{answered, fed, terminal};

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
