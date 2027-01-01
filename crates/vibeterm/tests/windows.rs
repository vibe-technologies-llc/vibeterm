use std::{collections::BTreeMap, fs, thread, time::Duration};

use wayland_client::protocol::wl_data_device_manager::DndAction;
use zbus::connection::Builder;

use crate::{
    giver::{Giver, SIDE},
    hands::Frame,
    hosted::{Hosted, soon},
};

const KEEP_ALL_READ: &str = "stty raw -echo; printf ready > $OUT/ready; exec cat > $OUT/read";
const TELL_THE_SIZE: &str = "trap 'stty size >> $OUT/sizes' WINCH; stty size > $OUT/sizes; \
                             while :; do sleep 0.05; done";
const ASK_THE_CURSOR: &str = "p() { stty raw -echo min 1 time 5; printf '\\033[6n'; dd bs=16 count=1 > $OUT/pos 2>/dev/null; stty sane; }";

fn last_size(sizes: &str) -> Option<(u32, u32)> {
    let (rows, columns) = sizes.lines().last()?.split_once(' ')?;

    Some((rows.parse().ok()?, columns.parse().ok()?))
}

fn cursor_row(reply: &str) -> Option<u32> {
    let body = reply.strip_prefix("\x1b[")?.strip_suffix('R')?;
    let (row, _) = body.split_once(';')?;

    row.parse().ok()
}

#[test]
fn keys_reach_the_program_as_they_are_typed() {
    let Some(mut hosted) = Hosted::running(KEEP_ALL_READ) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");
    hosted.hands.say("Hello, World! ~/{a}");
    hosted.hands.strike("up");
    hosted.hands.strike("ctrl+c");
    hosted.hands.strike("alt+x");
    hosted.hands.strike("shift+tab");

    let wanted = "Hello, World! ~/{a}\x1b[A\x03\x1bx\x1b[Z";
    let read = hosted.wait_for("read", |text| text.len() >= wanted.len());

    assert_eq!(read, wanted);
}

#[test]
fn a_program_that_asks_is_told_of_the_pointer() {
    let program = format!("printf '\\033[?1002h\\033[?1006h'; {KEEP_ALL_READ}");
    let Some(mut hosted) = Hosted::running(&program) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .point_at(frame.x + frame.width * 2 / 3, frame.y + frame.height / 2);
    hosted.hands.click();
    hosted.hands.wheel(60.0);

    hosted.wait_for("read", |text| {
        let pressed = text.find("\x1b[<0;");
        let turned = text.find("\x1b[<65;");

        text.contains('m') && pressed.is_some() && pressed < turned
    });
}

#[test]
fn two_mouse_buttons_held_together_are_both_released_in_either_order() {
    let program = format!("printf '\\033[?1002h\\033[?1006h'; {KEEP_ALL_READ}");
    let Some(mut hosted) = Hosted::running(&program) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .point_at(frame.x + frame.width / 2, frame.y + frame.height / 2);

    hosted.hands.press();
    hosted.hands.press_right();
    hosted.hands.release();
    hosted.hands.release_right();

    hosted.hands.press();
    hosted.hands.press_right();
    hosted.hands.release_right();
    hosted.hands.release();

    let read = hosted.wait_for("read", |text| text.matches('m').count() >= 4);
    let events: Vec<(u32, char)> = read
        .split("\x1b[<")
        .skip(1)
        .filter_map(|part| {
            let (code, rest) = part.split_once(';')?;
            let end = rest.chars().find(|&c| c == 'M' || c == 'm')?;

            Some((code.parse().ok()?, end))
        })
        .collect();

    assert_eq!(
        events,
        vec![
            (0, 'M'),
            (2, 'M'),
            (0, 'm'),
            (2, 'm'),
            (0, 'M'),
            (2, 'M'),
            (2, 'm'),
            (0, 'm'),
        ]
    );
}

#[test]
fn changing_tab_while_a_mouse_button_is_held_releases_it() {
    let program = format!("printf '\\033[?1002h\\033[?1006h'; {KEEP_ALL_READ}");
    let Some(mut hosted) = Hosted::running(&program) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .point_at(frame.x + frame.width / 2, frame.y + frame.height / 2);
    hosted.hands.press();
    hosted.wait_for("read", |text| {
        text.contains("\x1b[<0;") && text.contains('M')
    });

    hosted.hands.strike("ctrl+shift+t");

    let read = hosted.wait_for("read", |text| text.contains('m'));

    hosted.hands.release();
    thread::sleep(Duration::from_millis(150));

    let after = hosted.wait_for("read", |_| true);

    assert_eq!(read.matches('m').count(), 1);
    assert_eq!(after, read);
}

#[test]
fn a_window_that_fills_the_screen_and_shrinks_again_tells_its_program() {
    let Some(mut hosted) = Hosted::running(TELL_THE_SIZE) else {
        return;
    };

    let first = hosted.wait_for("sizes", |sizes| last_size(sizes).is_some());

    assert_eq!(last_size(&first), Some((16, 70)));

    hosted.hands.strike("f11");
    hosted.wait_for("sizes", |sizes| {
        last_size(sizes).is_some_and(|(rows, columns)| rows > 30 && columns > 100)
    });

    hosted.hands.strike("f11");
    hosted.wait_for("sizes", |sizes| last_size(sizes) == Some((16, 70)));
}

#[test]
fn a_window_is_made_larger_by_its_corner() {
    let Some(mut hosted) = Hosted::running(TELL_THE_SIZE) else {
        return;
    };

    hosted.wait_for("sizes", |sizes| last_size(sizes).is_some());

    let frame = hosted.wait_for_windows(1)[0];
    let corner = (frame.x + frame.width + 2, frame.y + frame.height + 2);

    hosted.hands.drag(corner, (corner.0 + 120, corner.1 + 100));

    hosted.wait_for("sizes", |sizes| {
        last_size(sizes).is_some_and(|(rows, columns)| rows > 18 && columns > 78)
    });
}

#[test]
fn a_word_taken_by_two_clicks_is_copied_and_pasted() {
    let program = format!("yes abcdefg-wordy | head -c 6000 | tr '\\n' ' '; {KEEP_ALL_READ}");
    let Some(mut hosted) = Hosted::running(&program) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .point_at(frame.x + frame.width * 2 / 3, frame.y + frame.height / 2);
    hosted.hands.click();
    hosted.hands.click();
    hosted.hands.strike("ctrl+shift+c");
    hosted.hands.strike("ctrl+shift+v");
    hosted.wait_for("read", |text| text == "abcdefg-wordy");
}

#[test]
fn what_is_searched_for_while_selecting_by_the_keyboard_is_selected_and_copied() {
    let program = format!("printf 'a needle one needle two\\n'; {KEEP_ALL_READ}");
    let Some(mut hosted) = Hosted::running(&program) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");
    hosted.wait_for_windows(1);

    hosted.hands.strike("ctrl+shift+ ");
    hosted.hands.say("/needle\n");
    hosted.hands.say("vny");
    hosted.hands.strike("ctrl+shift+v");
    hosted.wait_for("read", |text| text == "needle one n");
}

#[test]
fn what_was_searched_for_is_looked_for_again_after_the_field_is_escaped() {
    let program = format!("printf 'a needle one needle two needle ten\\n'; {KEEP_ALL_READ}");
    let Some(mut hosted) = Hosted::running(&program) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");
    hosted.wait_for_windows(1);

    hosted.hands.strike("ctrl+shift+ ");
    hosted.hands.say("/needle\n");
    hosted.hands.say("/zz");
    hosted.hands.strike("escape");

    for keys in ["n", "v?\n"] {
        hosted.hands.say(keys);
        thread::sleep(Duration::from_millis(200));
    }

    hosted.hands.say("y");
    hosted.hands.strike("ctrl+shift+v");
    hosted.wait_for("read", |text| text == "needle one n");
}

#[test]
fn a_sequence_of_strokes_opens_a_tab() {
    let keys = "[keys]\nopen-tab = \"ctrl+a>c\"";
    let Some(mut hosted) = Hosted::with_settings(keys) else {
        return;
    };

    hosted.hands.say("tab=one; echo $tab > $OUT/first\n");
    hosted.wait_for("first", |text| text == "one\n");

    hosted.hands.strike("ctrl+a");
    hosted.hands.strike("c");
    hosted.hands.say("echo \"<$tab>\" > $OUT/second\n");
    hosted.wait_for("second", |text| text == "<>\n");
}

#[test]
fn nothing_struck_in_a_sequence_reaches_the_program() {
    let bound = "[keys]\nopen-tab = \"ctrl+a>c\"\n[send]\n\"ctrl+a>ctrl+a\" = \"sent,\"";
    let Some(mut hosted) = Hosted::running_with_terminal_settings(bound, KEEP_ALL_READ) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");
    hosted.wait_for_windows(1);

    for second in ["x", "escape", "ctrl+a"] {
        hosted.hands.strike("ctrl+a");
        hosted.hands.strike(second);
    }

    hosted.hands.say("done");

    let read = hosted.wait_for("read", |text| text.ends_with("done"));

    assert_eq!(read, "sent,done");
}

#[test]
fn a_menu_copies_and_pastes_and_keeps_its_keys_from_the_program() {
    let program = format!("yes abcdefg-wordy | head -c 6000 | tr '\\n' ' '; {KEEP_ALL_READ}");
    let Some(mut hosted) = Hosted::running(&program) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .point_at(frame.x + frame.width / 2, frame.y + frame.height / 2);
    hosted.hands.click();
    hosted.hands.click();

    for item in ["c", "p"] {
        hosted.hands.click_right();
        thread::sleep(Duration::from_millis(200));
        hosted.hands.say(item);
        hosted.hands.strike("enter");
    }

    hosted.wait_for("read", |text| text == "abcdefg-wordy");
}

#[test]
fn a_program_that_asks_for_the_mouse_is_told_of_the_right_button_unless_shift_is_held() {
    let program = format!("printf '\\033[?1000h\\033[?1006h'; {KEEP_ALL_READ}");
    let Some(mut hosted) = Hosted::running(&program) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .point_at(frame.x + frame.width / 2, frame.y + frame.height / 2);
    hosted.hands.click_right();
    hosted.hands.say("x");

    let read = hosted.wait_for("read", |text| text.ends_with('x'));

    assert!(read.starts_with("\x1b[<2;"), "{read:?}");
}

#[test]
fn a_click_in_a_marked_prompt_moves_the_shells_cursor() {
    let Some(mut hosted) = Hosted::with_the_shell("/bin/bash") else {
        return;
    };

    hosted
        .hands
        .say("PS1='\\[\\e]133;A\\a\\]> \\[\\e]133;B\\a\\]'; printf '\\033[2J\\033[5;1H'; echo up > $OUT/ready\n");
    hosted.wait_for("ready", |text| text == "up\n");

    let frame = hosted.wait_for_windows(1)[0];
    let body = "a".repeat(220);

    hosted.hands.say(&format!("echo {body}"));
    hosted
        .hands
        .point_at(frame.x + frame.width / 4, frame.y + frame.height / 2);
    hosted.hands.click();
    hosted.hands.say("X");
    hosted.hands.strike("ctrl+e");
    hosted.hands.say(" > $OUT/moved\n");

    let moved = hosted.wait_for("moved", |text| text.ends_with('\n'));
    let trimmed = moved.trim_end_matches('\n');

    assert!(trimmed.contains('X'), "{trimmed}");
    assert!(!trimmed.ends_with('X'), "{trimmed}");
}

#[test]
fn a_click_that_focuses_another_pane_does_not_move_its_cursor() {
    let Some(mut hosted) = Hosted::with_the_shell("/bin/bash") else {
        return;
    };

    hosted
        .hands
        .say("PS1='\\[\\e]133;A\\a\\]> \\[\\e]133;B\\a\\]'; printf '\\033[2J\\033[5;1H'; echo up > $OUT/left\n");
    hosted.wait_for("left", |text| text == "up\n");

    let body = "a".repeat(140);

    hosted.hands.say(&format!("echo {body}"));
    hosted.hands.strike("ctrl+shift+d");
    hosted.hands.say("echo up > $OUT/right\n");
    hosted.wait_for("right", |text| text == "up\n");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .point_at(frame.x + frame.width / 4, frame.y + frame.height / 2);
    hosted.hands.click();
    hosted.hands.say("X");
    hosted.hands.strike("ctrl+e");
    hosted.hands.say(" > $OUT/unmoved\n");

    let unmoved = hosted.wait_for("unmoved", |text| text.ends_with('\n'));

    assert_eq!(unmoved.trim_end_matches('\n'), format!("{body}X"));
}

#[test]
fn tabs_have_shells_of_their_own_and_the_window_goes_with_the_last() {
    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("tab=one; echo $tab > $OUT/first\n");
    hosted.wait_for("first", |text| text == "one\n");

    hosted.hands.strike("ctrl+shift+t");
    hosted.hands.say("echo \"<$tab>\" > $OUT/second\n");
    hosted.wait_for("second", |text| text == "<>\n");

    hosted.hands.say("exit\n");
    hosted.hands.say("echo \"<$tab>\" > $OUT/third\n");
    hosted.wait_for("third", |text| text == "<one>\n");

    hosted.hands.say("exit\n");

    assert!(hosted.wait_for_the_end());
}

#[test]
fn a_strip_that_is_there_only_for_several_tabs_takes_its_rows_and_gives_them_back() {
    for tabs_at in ["top", "bottom"] {
        let Some(mut hosted) = Hosted::with_window_settings(&format!(
            "tab-strip = \"several\"\ntabs-at = \"{tabs_at}\""
        )) else {
            return;
        };
        let told = |hosted: &mut Hosted, name: &str| -> (u32, u32) {
            hosted.hands.say(&format!("stty size > $OUT/{name}\n"));

            let size = hosted.wait_for(name, |text| text.ends_with('\n'));

            last_size(size.trim_end()).unwrap()
        };

        let alone = told(&mut hosted, "alone");

        hosted.hands.strike("ctrl+shift+t");

        let beside = told(&mut hosted, "beside");

        hosted.hands.say("exit\n");

        let after = told(&mut hosted, "after");

        assert!(beside.0 < alone.0, "{tabs_at}: {alone:?} {beside:?}");
        assert_eq!(beside.1, alone.1, "{tabs_at}");
        assert_eq!(after, alone, "{tabs_at}");
    }
}

#[test]
fn control_deletes_a_piece_of_a_path_in_the_shell() {
    let Some(mut hosted) = Hosted::with_the_shell("/bin/bash") else {
        return;
    };

    hosted
        .hands
        .say("true > $OUT/ready; echo is-up > $OUT/ready\n");
    hosted.wait_for("ready", |text| text == "is-up\n");

    hosted.hands.say("echo a/b/cd");
    hosted.hands.strike("ctrl+backspace");
    hosted.hands.say("e > $OUT/word\n");
    hosted.wait_for("word", |text| text == "a/b/e\n");
}

#[test]
fn files_dropped_are_typed_as_paths_whether_they_may_be_copied_or_only_moved() {
    let Some(mut hosted) = Hosted::running(KEEP_ALL_READ) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");

    let window = hosted.wait_for_windows(1)[0];
    let is_the_giver = |frame: &Frame| frame.width == SIDE;

    for (count, actions) in [DndAction::Copy, DndAction::Move].into_iter().enumerate() {
        let giver = Giver::of(
            "file:///tmp/a%20b.png\r\nfile:///tmp/c\r\n",
            actions,
            &hosted.socket(),
        );
        let frames = hosted.wait_for_windows(2 + count);
        let from = frames
            .iter()
            .copied()
            .filter(is_the_giver)
            .nth(count)
            .unwrap();
        let to = [0, window.height - 1]
            .map(|down| (window.x + window.width / 2, window.y + down))
            .into_iter()
            .max_by_key(|(_, y)| (y - from.y).abs())
            .unwrap();

        hosted
            .hands
            .drag((from.x + SIDE / 2, from.y + SIDE / 2), to);
        soon(|| giver.is_done().then_some(()));
    }

    hosted.wait_for("read", |text| text == "'/tmp/a b.png' /tmp/c ".repeat(2));
}

#[test]
fn keys_that_go_to_a_tab_leave_the_settings_for_it() {
    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("tab=one; echo $tab > $OUT/first\n");
    hosted.wait_for("first", |text| text == "one\n");
    hosted.hands.strike("ctrl+shift+t");
    hosted.hands.say("tab=two; echo $tab > $OUT/second\n");
    hosted.wait_for("second", |text| text == "two\n");

    for (chord, told, wanted) in [
        ("ctrl+tab", "next", "one\n"),
        ("ctrl+shift+tab", "previous", "two\n"),
        ("alt+1", "by-number", "one\n"),
        ("ctrl+shift+w", "closed", "one\n"),
    ] {
        hosted.hands.strike("ctrl+,");
        hosted.hands.strike(chord);
        hosted.hands.say(&format!("echo $tab > $OUT/{told}\n"));
        hosted.wait_for(told, |text| text == wanted);
    }
}

#[test]
fn a_tab_named_by_hand_keeps_its_name_over_title_changes() {
    const FIRST_TAB: (i32, i32) = (40, 22);

    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("echo up > $OUT/ready\n");
    hosted.wait_for("ready", |text| text == "up\n");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .point_at(frame.x + FIRST_TAB.0, frame.y + FIRST_TAB.1);
    hosted.hands.click();
    hosted.hands.click();
    hosted.hands.say("deploy\n");

    soon(|| {
        hosted
            .hands
            .titles()
            .iter()
            .any(|title| title == "deploy")
            .then_some(())
    });

    hosted
        .hands
        .say("printf '\\033]2;ignored\\007'; echo done > $OUT/done\n");
    hosted.wait_for("done", |text| text == "done\n");

    assert!(hosted.hands.titles().iter().any(|title| title == "deploy"));
}

#[test]
fn windows_tabs_splits_folders_and_names_come_back_when_restore_is_on() {
    const FIRST_TAB: (i32, i32) = (40, 22);

    let Some(mut hosted) = Hosted::with_restore(true) else {
        return;
    };

    let dir_a = hosted.path("dir-a");
    let dir_b = hosted.path("dir-b");
    let dir_c = hosted.path("dir-c");

    std::fs::create_dir(&dir_a).unwrap();
    std::fs::create_dir(&dir_b).unwrap();
    std::fs::create_dir(&dir_c).unwrap();

    hosted.hands.say("cd $OUT/dir-a && echo up > $OUT/t1\n");
    hosted.wait_for("t1", |text| text == "up\n");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .point_at(frame.x + FIRST_TAB.0, frame.y + FIRST_TAB.1);
    hosted.hands.click();
    hosted.hands.click();
    hosted.hands.say("deploy\n");

    soon(|| {
        hosted
            .hands
            .titles()
            .iter()
            .any(|title| title == "deploy")
            .then_some(())
    });

    hosted.hands.strike("ctrl+shift+t");
    hosted.hands.say("cd $OUT/dir-b && echo up > $OUT/t2a\n");
    hosted.wait_for("t2a", |text| text == "up\n");

    hosted.hands.strike("ctrl+shift+d");
    hosted.hands.say("cd $OUT/dir-c && echo up > $OUT/t2b\n");
    hosted.wait_for("t2b", |text| text == "up\n");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .point_at(frame.x + frame.width - 18, frame.y + 22);
    hosted.hands.click();

    assert!(hosted.wait_for_the_end());
    assert_eq!(hosted.state_files().len(), 1);

    hosted.restart(&[]);

    hosted.hands.say("pwd > $OUT/restored-t2b\n");
    hosted.wait_for("restored-t2b", |text| {
        text == format!("{}\n", dir_c.display())
    });

    hosted.hands.strike("ctrl+alt+left");
    hosted.hands.say("pwd > $OUT/restored-t2a\n");
    hosted.wait_for("restored-t2a", |text| {
        text == format!("{}\n", dir_b.display())
    });

    hosted.hands.strike("alt+1");

    soon(|| {
        hosted
            .hands
            .titles()
            .iter()
            .any(|title| title == "deploy")
            .then_some(())
    });

    hosted.hands.say("pwd > $OUT/restored-t1\n");
    hosted.wait_for("restored-t1", |text| {
        text == format!("{}\n", dir_a.display())
    });
}

#[test]
fn nothing_is_written_when_restore_is_off_and_execute_or_folder_restores_nothing() {
    let Some(mut off) = Hosted::with_restore(false) else {
        return;
    };

    off.hands.say("echo up > $OUT/off\n");
    off.wait_for("off", |text| text == "up\n");
    off.hands.say("exit\n");

    assert!(off.wait_for_the_end());
    assert!(off.state_files().is_empty());

    drop(off);

    let Some(mut hosted) = Hosted::with_restore(true) else {
        return;
    };

    let other = hosted.path("other-dir");

    std::fs::create_dir(&other).unwrap();

    hosted.hands.say("echo up > $OUT/first\n");
    hosted.wait_for("first", |text| text == "up\n");
    hosted.hands.strike("ctrl+shift+t");
    hosted.hands.say("echo up > $OUT/second\n");
    hosted.wait_for("second", |text| text == "up\n");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .point_at(frame.x + frame.width - 18, frame.y + 22);
    hosted.hands.click();

    assert!(hosted.wait_for_the_end());
    assert_eq!(hosted.state_files().len(), 1);

    let ran = hosted.launched_beside(&["-e", "/bin/sh", "-c", "echo ran > $OUT/ran"]);

    assert!(ran.status.success());

    hosted.wait_for("ran", |text| text == "ran\n");

    let other_arg = other.to_string_lossy().into_owned();

    hosted.restart(&["--working-directory", &other_arg]);
    hosted.hands.say("pwd > $OUT/folder\n");
    hosted.wait_for("folder", |text| text == format!("{}\n", other.display()));
    hosted.hands.say("exit\n");

    assert!(hosted.wait_for_the_end());
}

#[test]
fn opening_the_scrollback_runs_the_editor_and_removes_the_file_when_it_ends() {
    use std::{fs, os::unix::fs::PermissionsExt, path::Path};

    let dir = std::env::temp_dir().join(format!("vibeterm-editor-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);

    fs::create_dir_all(&dir).unwrap();

    let script = dir.join("vi");
    let body = "#!/bin/sh\n\
                printf '%s\\n' \"$@\" > \"$OUT/args\"\n\
                for arg in \"$@\"; do\n\
                    case \"$arg\" in\n\
                        +*) ;;\n\
                        *) cp \"$arg\" \"$OUT/copied\"; printf '%s' \"$arg\" > \"$OUT/seen-path\" ;;\n\
                    esac\n\
                done\n";

    fs::write(&script, body).unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();

    let Some(mut hosted) = Hosted::with_editor("[keys]\nedit-scrollback = \"f10\"", &script) else {
        let _ = fs::remove_dir_all(&dir);

        return;
    };

    hosted
        .hands
        .say("printf 'alpha-scrollback\\nbeta-scrollback\\n'; echo ready > $OUT/ready\n");
    hosted.wait_for("ready", |text| text == "ready\n");
    hosted.hands.strike("f10");

    let copied = hosted.wait_for("copied", |text| text.contains("beta-scrollback"));
    let seen_path = hosted.wait_for("seen-path", |text| !text.is_empty());
    let args = hosted.wait_for("args", |text| text.contains('\n'));

    assert!(copied.contains("alpha-scrollback\n"));
    assert!(copied.contains("beta-scrollback\n"));
    assert!(args.starts_with('+'), "{args:?}");

    soon(|| (!Path::new(seen_path.trim()).exists()).then_some(()));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn the_settings_stay_a_tab_when_another_is_gone_to() {
    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("echo up > $OUT/first\n");
    hosted.wait_for("first", |text| text == "up\n");
    hosted.hands.strike("ctrl+,");
    hosted.hands.strike("ctrl+tab");
    hosted.hands.say("echo here > $OUT/beside\n");
    hosted.wait_for("beside", |text| text == "here\n");
    hosted.hands.strike("ctrl+tab");
    hosted.hands.say("echo lost > $OUT/lost\n");
    hosted.hands.strike("ctrl+tab");
    hosted
        .hands
        .say("[ -e $OUT/lost ] || echo kept > $OUT/back\n");
    hosted.wait_for("back", |text| text == "kept\n");
}

#[test]
fn a_finger_tap_on_a_tab_focuses_it() {
    const FIRST_TAB: (i32, i32) = (40, 22);

    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("tab=one; echo $tab > $OUT/first\n");
    hosted.wait_for("first", |text| text == "one\n");
    hosted.hands.strike("ctrl+shift+t");
    hosted.hands.say("tab=two; echo $tab > $OUT/second\n");
    hosted.wait_for("second", |text| text == "two\n");

    let frame = hosted.wait_for_windows(1)[0];

    hosted
        .hands
        .tap(frame.x + FIRST_TAB.0, frame.y + FIRST_TAB.1);
    hosted.hands.say("echo $tab > $OUT/tapped\n");
    hosted.wait_for("tapped", |text| text == "one\n");
}

#[test]
fn a_finger_taps_and_scrolls_a_program_that_takes_the_mouse() {
    let program = format!("printf '\\033[?1002h\\033[?1006h'; {KEEP_ALL_READ}");
    let Some(mut hosted) = Hosted::running(&program) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");

    let frame = hosted.wait_for_windows(1)[0];
    let center = (frame.x + frame.width / 2, frame.y + frame.height / 2);

    hosted.hands.tap(center.0, center.1);
    hosted
        .hands
        .touch_drag((center.0, center.1 + 60), (center.0, center.1 - 60));

    hosted.wait_for("read", |text| {
        let pressed = text.find("\x1b[<0;");
        let turned = text.find("\x1b[<65;");

        text.contains('m') && pressed.is_some() && pressed < turned
    });
}

#[test]
fn a_see_through_window_with_blur_toggles_and_resizes_cleanly() {
    let Some(mut hosted) = Hosted::running(TELL_THE_SIZE) else {
        return;
    };

    hosted.wait_for("sizes", |sizes| last_size(sizes) == Some((16, 70)));

    let blurred = "\
[window]
columns = 70
lines = 16
opacity = 0.8
blur = true

[terminal]
shell = \"/bin/sh\"

[cursor]
blink = false
";

    std::fs::write(hosted.path("vibeterm/config.toml"), blurred).unwrap();
    hosted.hands.strike("f11");
    hosted.wait_for("sizes", |sizes| {
        last_size(sizes).is_some_and(|(rows, columns)| rows > 30 && columns > 100)
    });

    hosted.hands.strike("f11");
    hosted.wait_for("sizes", |sizes| last_size(sizes) == Some((16, 70)));

    std::fs::write(
        hosted.path("vibeterm/config.toml"),
        blurred.replace("blur = true", "blur = false"),
    )
    .unwrap();
    hosted.hands.strike("f11");
    hosted.wait_for("sizes", |sizes| {
        last_size(sizes).is_some_and(|(rows, columns)| rows > 30 && columns > 100)
    });
}

#[test]
fn typing_in_all_sends_to_both_panes_and_leaves_out_a_hidden_password_both_ways() {
    let Some(mut hosted) = Hosted::with_settings("[keys]\ntype-in-all = \"f10\"") else {
        return;
    };

    hosted
        .hands
        .say("pane=one; secret123() { echo leaked > $OUT/leaked; }; echo up > $OUT/one-up\n");
    hosted.wait_for("one-up", |text| text == "up\n");

    hosted.hands.strike("ctrl+shift+d");
    hosted.hands.say("pane=two; echo up > $OUT/two-up\n");
    hosted.wait_for("two-up", |text| text == "up\n");

    hosted.hands.strike("f10");
    hosted.hands.say("echo both > $OUT/both-$pane\n");
    hosted.wait_for("both-one", |text| text == "both\n");
    hosted.wait_for("both-two", |text| text == "both\n");

    hosted.hands.strike("f10");
    hosted.hands.say(
        "stty -echo; printf ready > $OUT/pw-ready; IFS= read -r pw; stty echo; printf '%s\\n' \"$pw\" > $OUT/pw\n",
    );
    hosted.wait_for("pw-ready", |text| text == "ready");

    hosted.hands.strike("f10");
    hosted.hands.strike("ctrl+alt+left");
    hosted.hands.say("echo only-one > $OUT/only-one\n");
    hosted.wait_for("only-one", |text| text == "only-one\n");

    assert!(!hosted.path("pw").exists());

    hosted.hands.strike("ctrl+alt+right");
    hosted.hands.say("secret123\n");
    hosted.wait_for("pw", |text| text == "secret123\n");

    hosted.hands.say("echo after > $OUT/after-$pane\n");
    hosted.wait_for("after-one", |text| text == "after\n");
    hosted.wait_for("after-two", |text| text == "after\n");

    assert!(!hosted.path("leaked").exists());
}

#[test]
fn a_tab_dragged_out_is_a_window_and_dragged_back_a_tab_again() {
    const SECOND_TAB: (i32, i32) = (300, 22);
    const FIRST_TAB: (i32, i32) = (40, 22);

    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("echo up > $OUT/first\n");
    hosted.wait_for("first", |text| text == "up\n");
    hosted.hands.strike("ctrl+shift+t");
    hosted.hands.say("tab=two; echo $tab > $OUT/second\n");
    hosted.wait_for("second", |text| text == "two\n");

    let first = hosted.wait_for_windows(1)[0];
    let within = |frame: Frame, at: (i32, i32)| (frame.x + at.0, frame.y + at.1);

    hosted.hands.drag(
        within(first, SECOND_TAB),
        (first.x + 200, first.y + first.height + 90),
    );

    let apart = hosted
        .wait_for_windows(2)
        .into_iter()
        .find(|frame| *frame != first)
        .unwrap();

    hosted.hands.say("echo \"$tab apart\" > $OUT/apart\n");
    hosted.wait_for("apart", |text| text == "two apart\n");

    if !hosted.hands.can_carry_windows {
        return;
    }

    hosted
        .hands
        .drag(within(apart, FIRST_TAB), within(first, SECOND_TAB));
    hosted.wait_for_windows(1);

    hosted.hands.say("echo \"$tab back\" > $OUT/back\n");
    hosted.wait_for("back", |text| text == "two back\n");
}

#[test]
fn a_tab_let_go_of_right_under_the_strip_is_a_window_and_splits_nothing() {
    const SECOND_TAB: (i32, i32) = (300, 22);
    const RIGHT_UNDER_THE_STRIP: (i32, i32) = (300, 100);

    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("stty size > $OUT/first\n");

    let whole = hosted.wait_for("first", |text| text.ends_with('\n'));

    hosted.hands.strike("ctrl+shift+t");
    hosted.hands.say("echo up > $OUT/second\n");
    hosted.wait_for("second", |text| text == "up\n");

    let first = hosted.wait_for_windows(1)[0];
    let within = |at: (i32, i32)| (first.x + at.0, first.y + at.1);

    hosted
        .hands
        .drag(within(SECOND_TAB), within(RIGHT_UNDER_THE_STRIP));
    hosted.wait_for_windows(2);

    hosted.hands.say("stty size > $OUT/apart\n");

    assert_eq!(hosted.wait_for("apart", |text| text.ends_with('\n')), whole);
}

#[test]
fn what_was_copied_outlives_the_window_it_was_copied_in() {
    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("echo up > $OUT/first\n");
    hosted.wait_for("first", |text| text == "up\n");
    hosted.hands.strike("ctrl+shift+n");

    let frames = hosted.wait_for_windows(2);
    let first = frames[0];
    let second = frames[1];

    hosted
        .hands
        .say("clear; yes abcdefg-wordy | head -c 6000 | tr '\\n' ' '; echo up > $OUT/second\n");
    hosted.wait_for("second", |text| text == "up\n");
    hosted.hands.point_at(
        second.x + second.width * 2 / 3,
        second.y + second.height / 2,
    );
    hosted.hands.click();
    hosted.hands.click();
    hosted.hands.strike("ctrl+shift+c");
    hosted.hands.say("exit\n");

    assert_eq!(hosted.wait_for_windows(1), [first]);

    hosted.hands.say("echo ");
    hosted.hands.strike("ctrl+shift+v");
    hosted.hands.say(" > $OUT/pasted\n");
    hosted.wait_for("pasted", |text| text == "abcdefg-wordy\n");
}

#[test]
fn a_program_that_is_not_there_is_told_of_where_it_was_launched() {
    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("echo up > $OUT/first\n");
    hosted.wait_for("first", |text| text == "up\n");

    let missing = hosted.launched_beside(&["-e", "/nowhere/at-all"]);
    let told = String::from_utf8_lossy(&missing.stderr).into_owned();

    assert!(!missing.status.success());
    assert!(told.contains("/nowhere/at-all"), "{told}");
    assert!(told.contains("No such file"), "{told}");

    let there = hosted.launched_beside(&["-e", "/bin/sh", "-c", "echo ran > $OUT/ran"]);

    assert!(there.status.success());

    hosted.wait_for("ran", |text| text == "ran\n");
    hosted.wait_for_windows(1);
}

#[test]
fn a_closed_pane_comes_back_in_its_split_with_what_it_wrote_meanwhile() {
    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("pane=left; echo $pane > $OUT/left\n");
    hosted.wait_for("left", |text| text == "left\n");

    hosted.hands.strike("ctrl+shift+d");

    for _ in 0..3 {
        hosted.hands.strike("ctrl+alt+shift+left");
    }

    hosted.hands.say(&format!(
        "pane=right; {ASK_THE_CURSOR}; stty size > $OUT/before; \
         (while [ ! -e $OUT/closed ]; do sleep 0.05; done; printf '\\033[10;1H'; echo wrote > $OUT/wrote) &\n"
    ));

    let before = hosted.wait_for("before", |text| last_size(text).is_some());
    let (_, before_columns) = last_size(&before).unwrap();

    assert!(before_columns > 36, "{before}");

    hosted.hands.strike("ctrl+shift+w");
    hosted.hands.say("echo $pane > $OUT/closed\n");
    hosted.wait_for("closed", |text| text == "left\n");
    hosted.wait_for("wrote", |text| text == "wrote\n");

    hosted.hands.strike("ctrl+shift+z");
    hosted.hands.say("p\n");

    let pos = hosted.wait_for("pos", |text| cursor_row(text).is_some());

    assert!(cursor_row(&pos).unwrap() >= 10, "{pos:?}");

    hosted
        .hands
        .say("echo $pane > $OUT/same; stty size > $OUT/after\n");
    hosted.wait_for("same", |text| text == "right\n");

    let after = hosted.wait_for("after", |text| last_size(text).is_some());

    assert_eq!(last_size(&after), last_size(&before));

    hosted.hands.strike("ctrl+alt+left");
    hosted.hands.say("echo $pane > $OUT/neighbour\n");
    hosted.wait_for("neighbour", |text| text == "left\n");
}

#[test]
fn a_closed_tab_comes_back_with_what_it_wrote_meanwhile() {
    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("tab=one; echo $tab > $OUT/first\n");
    hosted.wait_for("first", |text| text == "one\n");

    hosted.hands.strike("ctrl+shift+t");
    hosted.hands.say(&format!(
        "tab=two; {ASK_THE_CURSOR}; echo $tab > $OUT/second; \
         (while [ ! -e $OUT/closed ]; do sleep 0.05; done; printf '\\033[10;1H'; echo wrote > $OUT/wrote) &\n"
    ));
    hosted.wait_for("second", |text| text == "two\n");

    hosted.hands.strike("ctrl+shift+w");
    hosted.hands.say("echo $tab > $OUT/closed\n");
    hosted.wait_for("closed", |text| text == "one\n");
    hosted.wait_for("wrote", |text| text == "wrote\n");

    hosted.hands.strike("ctrl+shift+z");
    hosted.hands.say("p\n");

    let pos = hosted.wait_for("pos", |text| cursor_row(text).is_some());

    assert!(cursor_row(&pos).unwrap() >= 10, "{pos:?}");

    hosted.hands.say("echo $tab > $OUT/same\n");
    hosted.wait_for("same", |text| text == "two\n");

    hosted.hands.strike("alt+1");
    hosted.hands.say("echo $tab > $OUT/first-again\n");
    hosted.wait_for("first-again", |text| text == "one\n");

    hosted.hands.strike("alt+2");
    hosted.hands.say("echo $tab > $OUT/second-again\n");
    hosted.wait_for("second-again", |text| text == "two\n");
}

#[test]
fn what_was_closed_gets_a_hang_up_after_ten_seconds_and_cannot_come_back() {
    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted
        .hands
        .say("kept=home; stty size > $OUT/whole; echo $kept > $OUT/home\n");

    let whole = hosted.wait_for("whole", |text| last_size(text).is_some());

    hosted.wait_for("home", |text| text == "home\n");

    hosted.hands.strike("ctrl+shift+d");
    hosted.hands.say(
        "exec /bin/sh -c \"trap 'echo hung > \\$OUT/pane-hung; exit' HUP; echo up > \\$OUT/pane-up; read x\"\n",
    );
    hosted.wait_for("pane-up", |text| text == "up\n");
    hosted.hands.strike("ctrl+shift+w");

    hosted.hands.strike("ctrl+shift+t");
    hosted.hands.say(
        "exec /bin/sh -c \"trap 'echo hung > \\$OUT/tab-hung; exit' HUP; echo up > \\$OUT/tab-up; read x\"\n",
    );
    hosted.wait_for("tab-up", |text| text == "up\n");
    hosted.hands.strike("ctrl+shift+w");

    hosted.wait_for("pane-hung", |text| text == "hung\n");
    hosted.wait_for("tab-hung", |text| text == "hung\n");

    hosted.hands.strike("ctrl+shift+z");
    hosted
        .hands
        .say("echo $kept > $OUT/still-home; stty size > $OUT/after\n");
    hosted.wait_for("still-home", |text| text == "home\n");

    let after = hosted.wait_for("after", |text| last_size(text).is_some());

    assert_eq!(last_size(&after), last_size(&whole));
}

#[test]
fn a_window_opened_with_a_size_gives_its_program_that_size() {
    let Some(hosted) = Hosted::running_with(&["--size", "88x22"], TELL_THE_SIZE) else {
        return;
    };

    let first = hosted.wait_for("sizes", |sizes| last_size(sizes).is_some());

    assert_eq!(last_size(&first), Some((22, 88)));
    assert_eq!(first.lines().next(), Some("22 88"));
}

#[test]
fn a_new_tab_and_split_open_in_the_folder_of_the_pane_before() {
    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    let there = hosted.path("there");

    std::fs::create_dir(&there).unwrap();

    hosted.hands.say("cd $OUT/there && echo up > $OUT/ready\n");
    hosted.wait_for("ready", |text| text == "up\n");

    hosted.hands.strike("ctrl+shift+t");
    hosted.hands.say("pwd > $OUT/tab-folder\n");

    let tab_folder = hosted.wait_for("tab-folder", |text| text.ends_with('\n'));

    assert_eq!(tab_folder, format!("{}\n", there.display()));

    hosted.hands.strike("ctrl+shift+d");
    hosted.hands.say("pwd > $OUT/split-folder\n");

    let split_folder = hosted.wait_for("split-folder", |text| text.ends_with('\n'));

    assert_eq!(split_folder, format!("{}\n", there.display()));
}

#[test]
fn former_tab_tab_like_this_and_pane_swap_work_by_the_keyboard() {
    let settings = r#"
[keys]
former-tab = "ctrl+shift+`"
tab-like-this = "alt+shift+t"
swap-pane-left = "alt+shift+h"
swap-pane-right = "alt+shift+l"
"#;
    let Some(mut hosted) = Hosted::with_settings(settings) else {
        return;
    };

    let there = hosted.path("there");

    std::fs::create_dir(&there).unwrap();

    hosted
        .hands
        .say("tab=one; cd $OUT/there && echo $tab > $OUT/one\n");
    hosted.wait_for("one", |text| text == "one\n");

    hosted.hands.strike("alt+shift+t");
    hosted
        .hands
        .say("tab=two; pwd > $OUT/like-folder; echo $tab > $OUT/two\n");

    let like_folder = hosted.wait_for("like-folder", |text| text.ends_with('\n'));

    assert_eq!(like_folder, format!("{}\n", there.display()));

    hosted.wait_for("two", |text| text == "two\n");

    hosted.hands.strike("ctrl+shift+`");
    hosted.hands.say("echo $tab > $OUT/back-one\n");
    hosted.wait_for("back-one", |text| text == "one\n");

    hosted.hands.strike("ctrl+shift+`");
    hosted.hands.say("echo $tab > $OUT/back-two\n");
    hosted.wait_for("back-two", |text| text == "two\n");

    hosted.hands.strike("ctrl+,");
    hosted.hands.strike("ctrl+shift+`");
    hosted.hands.say("echo $tab > $OUT/after-settings\n");
    hosted.wait_for("after-settings", |text| text == "two\n");

    hosted.hands.say("pane=left; echo $pane > $OUT/pane-left\n");
    hosted.wait_for("pane-left", |text| text == "left\n");

    hosted.hands.strike("ctrl+shift+d");
    hosted
        .hands
        .say("pane=right; echo $pane > $OUT/pane-right\n");
    hosted.wait_for("pane-right", |text| text == "right\n");

    hosted.hands.strike("alt+shift+h");
    hosted.hands.say("echo $pane > $OUT/still-right\n");
    hosted.wait_for("still-right", |text| text == "right\n");

    hosted.hands.strike("ctrl+alt+right");
    hosted.hands.say("echo $pane > $OUT/now-on-right\n");
    hosted.wait_for("now-on-right", |text| text == "left\n");
}

#[test]
fn focus_follows_the_pointer_only_when_the_setting_is_on() {
    for follows in [false, true] {
        let Some(mut hosted) =
            Hosted::with_terminal_settings(&format!("focus-follows-mouse = {follows}"))
        else {
            return;
        };

        hosted.hands.say("pane=left; echo $pane > $OUT/left\n");
        hosted.wait_for("left", |text| text == "left\n");

        hosted.hands.strike("ctrl+shift+d");
        hosted.hands.say("pane=right; echo $pane > $OUT/right\n");
        hosted.wait_for("right", |text| text == "right\n");

        let frame = hosted.wait_for_windows(1)[0];

        hosted
            .hands
            .point_at(frame.x + frame.width / 4, frame.y + frame.height * 2 / 3);
        hosted.hands.say("echo $pane > $OUT/heard\n");

        let heard = hosted.wait_for("heard", |text| text.ends_with('\n'));
        let expected = if follows { "left\n" } else { "right\n" };

        assert_eq!(heard, expected, "focus-follows-mouse = {follows}");
    }
}

#[test]
fn the_middle_button_pastes_only_when_the_setting_is_on() {
    let program = format!("yes abcdefg-wordy | head -c 6000 | tr '\\n' ' '; {KEEP_ALL_READ}");

    for pastes in [true, false] {
        let Some(mut hosted) = Hosted::running_with_terminal_settings(
            &format!("middle-click-pastes = {pastes}"),
            &program,
        ) else {
            return;
        };

        hosted.wait_for("ready", |text| text == "ready");

        let frame = hosted.wait_for_windows(1)[0];

        hosted
            .hands
            .point_at(frame.x + frame.width * 2 / 3, frame.y + frame.height / 2);
        hosted.hands.click();
        hosted.hands.click();
        hosted.hands.click_middle();
        hosted.hands.say("!");

        let read = hosted.wait_for("read", |text| text.ends_with('!'));
        let expected = if pastes { "abcdefg-wordy!" } else { "!" };

        assert_eq!(read, expected, "middle-click-pastes = {pastes}");
    }
}

fn pane_ids_in_listing(text: &str) -> Vec<u64> {
    text.lines()
        .filter_map(|line| {
            line.trim_start()
                .strip_prefix("pane ")?
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
        .collect()
}

fn tab_ids_in_listing(text: &str) -> Vec<u64> {
    text.lines()
        .filter_map(|line| {
            line.trim_start()
                .strip_prefix("tab ")?
                .split_whitespace()
                .next()?
                .parse()
                .ok()
        })
        .collect()
}

#[test]
fn commands_from_outside_list_open_split_focus_and_send_and_never_reuse_closed_ids() {
    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };

    hosted.hands.say("echo ready > $OUT/ready\n");
    hosted.wait_for("ready", |text| text == "ready\n");

    let first_list = hosted.launched_beside(&["list"]);

    assert!(
        first_list.status.success(),
        "{}",
        String::from_utf8_lossy(&first_list.stderr)
    );

    let first_text = String::from_utf8(first_list.stdout).unwrap();
    let first_panes = pane_ids_in_listing(&first_text);
    let first_tabs = tab_ids_in_listing(&first_text);

    assert_eq!(first_panes.len(), 1, "{first_text}");
    assert_eq!(first_tabs.len(), 1, "{first_text}");

    let first_pane = first_panes[0];
    let first_tab = first_tabs[0];

    let json_list = hosted.launched_beside(&["list", "--json"]);

    assert!(json_list.status.success());

    let json_text = String::from_utf8(json_list.stdout).unwrap();

    assert!(json_text.starts_with("{\"windows\":[{\"id\":"));
    assert!(json_text.contains(&format!("\"id\":{first_pane}")));

    let work_dir = hosted.path("work-dir");

    std::fs::create_dir(&work_dir).unwrap();

    let opened = hosted.launched_beside(&[
        "open-tab",
        "--working-directory",
        work_dir.to_str().unwrap(),
        "-e",
        "/bin/sh",
        "-c",
        "pwd > $OUT/tab-pwd; exec /bin/sh",
    ]);

    assert!(
        opened.status.success(),
        "{}",
        String::from_utf8_lossy(&opened.stderr)
    );

    let second_pane: u64 = String::from_utf8(opened.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();

    assert_ne!(second_pane, first_pane);

    let tab_pwd = hosted.wait_for("tab-pwd", |text| text.ends_with('\n'));

    assert_eq!(tab_pwd, format!("{}\n", work_dir.display()));

    let split = hosted.launched_beside(&[
        "split",
        "--side",
        "down",
        "--pane",
        &second_pane.to_string(),
    ]);

    assert!(
        split.status.success(),
        "{}",
        String::from_utf8_lossy(&split.stderr)
    );

    let third_pane: u64 = String::from_utf8(split.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();

    assert_ne!(third_pane, first_pane);
    assert_ne!(third_pane, second_pane);

    let after_list = hosted.launched_beside(&["list"]);

    assert!(after_list.status.success());

    let after_text = String::from_utf8(after_list.stdout).unwrap();

    assert_eq!(
        pane_ids_in_listing(&after_text),
        vec![first_pane, second_pane, third_pane]
    );

    let send_third = hosted.launched_beside(&[
        "send",
        "--pane",
        &third_pane.to_string(),
        "--enter",
        "echo from-third > $OUT/third",
    ]);

    assert!(
        send_third.status.success(),
        "{}",
        String::from_utf8_lossy(&send_third.stderr)
    );

    hosted.wait_for("third", |text| text == "from-third\n");

    let send_no_enter = hosted.launched_beside(&[
        "send",
        "--pane",
        &first_pane.to_string(),
        "echo waited > $OUT/waited",
    ]);

    assert!(send_no_enter.status.success());

    thread::sleep(Duration::from_millis(200));

    assert!(!hosted.path("waited").exists());

    let press_enter =
        hosted.launched_beside(&["send", "--pane", &first_pane.to_string(), "--enter", ""]);

    assert!(press_enter.status.success());

    hosted.wait_for("waited", |text| text == "waited\n");

    let focus_first = hosted.launched_beside(&["focus", "--tab", &first_tab.to_string()]);

    assert!(focus_first.status.success());

    hosted.hands.say("echo focused-tab > $OUT/focused-tab\n");
    hosted.wait_for("focused-tab", |text| text == "focused-tab\n");

    let focus_third = hosted.launched_beside(&["focus", "--pane", &third_pane.to_string()]);

    assert!(focus_third.status.success());

    hosted.hands.say("exit\n");

    let closed_send = soon(|| {
        let output = hosted.launched_beside(&[
            "send",
            "--pane",
            &third_pane.to_string(),
            "--enter",
            "echo nope",
        ]);

        (!output.status.success()).then_some(output)
    });

    assert!(
        String::from_utf8_lossy(&closed_send.stderr).contains(&third_pane.to_string()),
        "{}",
        String::from_utf8_lossy(&closed_send.stderr)
    );
}

#[test]
fn programs_inside_a_pane_are_refused_by_default_while_a_plain_launch_still_works() {
    let Some(mut hosted) = Hosted::with_a_shell() else {
        return;
    };
    let bin = env!("CARGO_BIN_EXE_vibeterm");

    hosted.hands.say("echo ready > $OUT/ready\n");
    hosted.wait_for("ready", |text| text == "ready\n");

    let before = hosted.launched_beside(&["list"]);
    let before_text = String::from_utf8(before.stdout).unwrap();
    let pane_id = pane_ids_in_listing(&before_text)[0];
    let tab_id = tab_ids_in_listing(&before_text)[0];

    let script = format!(
        "{bin} list > $OUT/list.out 2> $OUT/list.err; echo $? > $OUT/list.rc; \
         {bin} open-tab > $OUT/tab.out 2> $OUT/tab.err; echo $? > $OUT/tab.rc; \
         {bin} split > $OUT/split.out 2> $OUT/split.err; echo $? > $OUT/split.rc; \
         {bin} focus --tab {tab_id} > $OUT/focus.out 2> $OUT/focus.err; echo $? > $OUT/focus.rc; \
         {bin} send --pane {pane_id} --enter 'echo pwned > $OUT/pwned' > $OUT/send.out 2> $OUT/send.err; echo $? > $OUT/send.rc; \
         {bin} -e /bin/sh -c 'echo launched > $OUT/launched'; echo done > $OUT/done\n"
    );

    hosted.hands.say(&script);
    hosted.wait_for("done", |text| text == "done\n");

    for name in ["list", "tab", "split", "focus", "send"] {
        let rc = std::fs::read_to_string(hosted.path(&format!("{name}.rc"))).unwrap();
        let out = std::fs::read_to_string(hosted.path(&format!("{name}.out"))).unwrap();
        let err = std::fs::read_to_string(hosted.path(&format!("{name}.err"))).unwrap();

        assert_ne!(rc.trim(), "0", "{name} should have failed: {err}");
        assert!(out.is_empty(), "{name} leaked stdout: {out}");
        assert!(
            err.contains("programs inside a pane are not allowed"),
            "{name} stderr: {err}"
        );
    }

    assert!(!hosted.path("pwned").exists());

    let after = hosted.launched_beside(&["list"]);
    let after_text = String::from_utf8(after.stdout).unwrap();

    assert_eq!(pane_ids_in_listing(&after_text), vec![pane_id]);
    assert_eq!(
        std::fs::read_to_string(hosted.path("launched")).unwrap(),
        "launched\n"
    );
}

#[test]
fn programs_inside_a_pane_are_obeyed_when_the_setting_is_on() {
    let Some(mut hosted) = Hosted::with_terminal_settings("obeys-programs-inside = true") else {
        return;
    };
    let bin = env!("CARGO_BIN_EXE_vibeterm");

    hosted.hands.say(&format!(
        "{bin} list > $OUT/list.out 2> $OUT/list.err; echo $? > $OUT/list.rc; \
         {bin} open-tab -e /bin/sh -c 'echo opened-inside > $OUT/opened' > $OUT/tab.out 2> $OUT/tab.err; echo $? > $OUT/tab.rc\n"
    ));

    hosted.wait_for("opened", |text| text == "opened-inside\n");
    hosted.wait_for("tab.rc", |text| text == "0\n");

    let list_rc = std::fs::read_to_string(hosted.path("list.rc")).unwrap();
    let list_out = std::fs::read_to_string(hosted.path("list.out")).unwrap();

    assert_eq!(list_rc, "0\n");
    assert!(list_out.contains("pane "), "{list_out}");
}

#[test]
fn send_refuses_hidden_input_production_hosts_and_unbracketed_multiline_text() {
    let Some(mut hosted) = Hosted::with_settings("[hosts.\"prod-*\"]\nproduction = true\n") else {
        return;
    };

    hosted
        .hands
        .say("stty -echo; echo hidden > $OUT/hidden; read secret; echo $secret > $OUT/secret\n");
    hosted.wait_for("hidden", |text| text == "hidden\n");

    let refused_hidden = soon(|| {
        let output = hosted.launched_beside(&["send", "--enter", "topsecret"]);

        (!output.status.success()).then_some(output)
    });
    let hidden_err = String::from_utf8_lossy(&refused_hidden.stderr);

    assert!(hidden_err.contains("hides what is typed"), "{hidden_err}");
    assert!(!hosted.path("secret").exists());

    let unbracketed = hosted.launched_beside(&[
        "open-tab",
        "-e",
        "/bin/sh",
        "-c",
        "echo unbracketed > $OUT/unbracketed; read x; echo \"$x\" > $OUT/ran",
    ]);

    assert!(unbracketed.status.success());

    let unbracketed_pane: u64 = String::from_utf8(unbracketed.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();

    hosted.wait_for("unbracketed", |text| text == "unbracketed\n");

    let refused_multiline = hosted.launched_beside(&[
        "send",
        "--pane",
        &unbracketed_pane.to_string(),
        "first\nsecond",
    ]);

    assert!(!refused_multiline.status.success());
    assert!(
        String::from_utf8_lossy(&refused_multiline.stderr).contains("--enter"),
        "{}",
        String::from_utf8_lossy(&refused_multiline.stderr)
    );

    thread::sleep(Duration::from_millis(200));

    assert!(!hosted.path("ran").exists());

    let fake_bin = hosted.path("fake-bin");

    std::fs::create_dir(&fake_bin).unwrap();
    std::os::unix::fs::symlink("/bin/sh", fake_bin.join("ssh")).unwrap();

    let prod_tab = hosted.launched_beside(&[
        "open-tab",
        "-e",
        fake_bin.join("ssh").to_str().unwrap(),
        "-c",
        "echo connected; sleep 30; true",
        "prod-db",
    ]);

    assert!(prod_tab.status.success());

    let prod_pane: u64 = String::from_utf8(prod_tab.stdout)
        .unwrap()
        .trim()
        .parse()
        .unwrap();

    let refused_prod = soon(|| {
        let output = hosted.launched_beside(&["send", "--pane", &prod_pane.to_string(), "echo hi"]);
        let stderr = String::from_utf8_lossy(&output.stderr);

        (!output.status.success() && stderr.contains("production host")).then_some(output)
    });

    assert!(
        String::from_utf8_lossy(&refused_prod.stderr).contains("prod-db"),
        "{}",
        String::from_utf8_lossy(&refused_prod.stderr)
    );
}

#[test]
fn multiline_text_sent_to_bracketed_bash_does_not_run_without_enter() {
    let Some(mut hosted) = Hosted::with_the_shell("/bin/bash") else {
        return;
    };

    hosted
        .hands
        .say("bind 'set enable-bracketed-paste on'; echo ready > $OUT/ready\n");
    hosted.wait_for("ready", |text| text == "ready\n");

    let sent = hosted.launched_beside(&["send", "echo a > $OUT/a\necho b > $OUT/b"]);

    assert!(
        sent.status.success(),
        "{}",
        String::from_utf8_lossy(&sent.stderr)
    );

    thread::sleep(Duration::from_millis(300));

    assert!(!hosted.path("a").exists());
    assert!(!hosted.path("b").exists());

    let run = hosted.launched_beside(&["send", "--enter", ""]);

    assert!(run.status.success());

    hosted.wait_for("a", |text| text == "a\n");
    hosted.wait_for("b", |text| text == "b\n");

    let sneaky = hosted.launched_beside(&["send", "\x1b[201~echo escaped > $OUT/escaped\r"]);

    assert!(sneaky.status.success());

    thread::sleep(Duration::from_millis(300));

    assert!(!hosted.path("escaped").exists());
}

#[test]
fn commands_fail_without_starting_vibeterm_when_none_is_running() {
    let folder = std::env::temp_dir().join(format!("vibeterm-none-running-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&folder);

    std::fs::create_dir_all(&folder).unwrap();

    let output = std::process::Command::new(env!("CARGO_BIN_EXE_vibeterm"))
        .args(["list"])
        .env("XDG_RUNTIME_DIR", &folder)
        .env("XDG_CONFIG_HOME", &folder)
        .env("WAYLAND_DISPLAY", "wayland-nobody")
        .output()
        .unwrap();

    let _ = std::fs::remove_dir_all(&folder);

    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("no running vibeterm"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn thread_switches(pid: u32) -> BTreeMap<u32, (String, u64, u64)> {
    let mut found = BTreeMap::new();
    let entries = fs::read_dir(format!("/proc/{pid}/task")).unwrap();

    for entry in entries.flatten() {
        let Some(tid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        let Ok(status) = fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        let mut name = String::new();
        let mut voluntary = 0;
        let mut nonvoluntary = 0;

        for line in status.lines() {
            if let Some(value) = line.strip_prefix("Name:") {
                name = value.trim().to_owned();
            } else if let Some(value) = line.strip_prefix("voluntary_ctxt_switches:") {
                voluntary = value.trim().parse().unwrap_or(0);
            } else if let Some(value) = line.strip_prefix("nonvoluntary_ctxt_switches:") {
                nonvoluntary = value.trim().parse().unwrap_or(0);
            }
        }

        found.insert(tid, (name, voluntary, nonvoluntary));
    }

    found
}

#[test]
fn an_idle_window_with_the_desktop_heard_wakes_for_nothing() {
    const REST: Duration = Duration::from_secs(6);
    const MOST_SWITCHES: u64 = 2;

    let Some(mut hosted) = Hosted::with_a_desktop() else {
        return;
    };

    hosted.hands.say("echo up > $OUT/ready\n");
    hosted.wait_for("ready", |text| text == "up\n");

    let address = hosted.bus_address().unwrap().to_owned();
    let connection = zbus::block_on(async { Builder::address(address.as_str()).build().await })
        .expect("a connection to the test session bus");

    soon(|| {
        let names: Vec<String> = zbus::block_on(async {
            let reply = connection
                .call_method(
                    Some("org.freedesktop.DBus"),
                    "/org/freedesktop/DBus",
                    Some("org.freedesktop.DBus"),
                    "ListNames",
                    &(),
                )
                .await
                .ok()?;

            reply.body().deserialize().ok()
        })?;

        (names.len() >= 3).then_some(())
    });

    drop(connection);
    thread::sleep(Duration::from_secs(2));

    let pid = hosted.terminal_pid();
    let before = thread_switches(pid);

    thread::sleep(REST);

    let after = thread_switches(pid);
    let mut woke = Vec::new();
    let mut stray = Vec::new();

    for (tid, (name, voluntary, nonvoluntary)) in &after {
        let (_, before_voluntary, before_nonvoluntary) =
            before.get(tid).cloned().unwrap_or_default();
        let delta_voluntary = voluntary.saturating_sub(before_voluntary);
        let delta_nonvoluntary = nonvoluntary.saturating_sub(before_nonvoluntary);

        if name == "zruntime" || name.starts_with("blocking-") {
            stray.push(format!("{tid} ({name})"));
        }

        if delta_voluntary + delta_nonvoluntary > MOST_SWITCHES {
            woke.push(format!(
                "{tid} ({name}): +{delta_voluntary} voluntary, +{delta_nonvoluntary} nonvoluntary"
            ));
        }
    }

    assert!(stray.is_empty(), "unexpected helper threads: {stray:?}");
    assert!(
        woke.is_empty(),
        "threads woke while idle:\n{}",
        woke.join("\n")
    );
}

fn hear_a_bell_and_go_back_to_idle(bell: &str) {
    const REST: Duration = Duration::from_secs(3);
    const MOST_SWITCHES: u64 = 2;
    const RING_TWICE: &str = "printf ready > $OUT/ready; sleep 1; printf '\\a'; sleep 0.05; \
                              printf '\\a'; stty raw -echo; printf rang > $OUT/rang; \
                              exec cat > $OUT/read";

    let setting = format!("bell = \"{bell}\"");
    let Some(mut hosted) = Hosted::running_with_terminal_settings(&setting, RING_TWICE) else {
        return;
    };

    hosted.wait_for("rang", |text| text == "rang");
    thread::sleep(Duration::from_secs(2));

    let pid = hosted.terminal_pid();
    let before = thread_switches(pid);

    thread::sleep(REST);

    let woke: Vec<String> = thread_switches(pid)
        .into_iter()
        .filter_map(|(tid, (name, voluntary, nonvoluntary))| {
            let (_, voluntary_before, nonvoluntary_before) =
                before.get(&tid).cloned().unwrap_or_default();

            let switches = voluntary.saturating_sub(voluntary_before)
                + nonvoluntary.saturating_sub(nonvoluntary_before);

            (switches > MOST_SWITCHES).then(|| format!("{tid} ({name}): +{switches}"))
        })
        .collect();

    assert!(woke.is_empty(), "threads woke after a {bell}: {woke:?}");

    hosted.hands.say("x");

    hosted.wait_for("read", |text| text == "x");
}

#[test]
fn a_window_is_idle_again_after_a_bell_that_flashed() {
    hear_a_bell_and_go_back_to_idle("flash");
}

#[test]
fn a_window_is_idle_again_after_a_bell_that_sounded() {
    hear_a_bell_and_go_back_to_idle("sound");
}

#[test]
fn a_window_is_idle_again_after_a_bell_that_did_both() {
    hear_a_bell_and_go_back_to_idle("both");
}

#[test]
fn a_window_is_idle_again_after_a_bell_that_did_nothing() {
    hear_a_bell_and_go_back_to_idle("none");
}

#[test]
fn what_a_label_of_ones_own_finds_is_typed_at_the_prompt_whole() {
    let settings = "[keys]\ntype-by-letters = \"ctrl+shift+u\"\n[labels]\nissue = '#(\\d+)'";
    let program = format!("printf 'see #42 here\\n'; {KEEP_ALL_READ}");

    let Some(mut hosted) = Hosted::running_with_terminal_settings(settings, &program) else {
        return;
    };

    hosted.wait_for("ready", |text| text == "ready");
    hosted.wait_for_windows(1);

    hosted.hands.strike("ctrl+shift+u");
    thread::sleep(Duration::from_millis(500));
    hosted.hands.say("a");
    hosted.hands.say(".");

    let read = hosted.wait_for("read", |text| text.ends_with('.'));

    assert_eq!(read, "#42.");
}

#[test]
fn a_window_starts_maximized_or_full_screen_with_no_frame_at_another_size() {
    for (settings, arguments) in [
        ("start = \"maximized\"", &[][..]),
        ("", &["--maximized"][..]),
        ("start = \"full-screen\"", &[][..]),
        ("start = \"maximized\"", &["--full-screen"][..]),
    ] {
        let Some(mut hosted) = Hosted::with_window_settings_and(settings, arguments, TELL_THE_SIZE)
        else {
            return;
        };

        let told = hosted.wait_for("sizes", |sizes| last_size(sizes).is_some());
        let frame = hosted.wait_for_windows(1)[0];

        let (rows, columns) = last_size(&told).unwrap();

        assert!(rows > 16 && columns > 70, "{settings} {arguments:?} {told}");
        assert_eq!(
            (frame.width, frame.height),
            (1200, 800),
            "{settings} {arguments:?}"
        );
        assert_eq!(
            std::fs::read_to_string(hosted.path("sizes")).unwrap(),
            told,
            "{settings} {arguments:?}"
        );
    }
}

#[test]
fn two_windows_of_one_process_have_options_of_their_own() {
    let Some(mut hosted) = Hosted::running_with(
        &["-o", "window.columns=60", "-o", "window.lines=12"],
        TELL_THE_SIZE,
    ) else {
        return;
    };

    let first = hosted.wait_for("sizes", |sizes| last_size(sizes).is_some());

    for (option, named) in [
        ("window.colour=red", "`window.colour` is no setting"),
        (
            "window.start=tiny",
            "the option `window.start=tiny` is not taken",
        ),
        ("window.gpu=other", "say it with --alone"),
    ] {
        let refused = hosted.launched_beside(&["-o", option, "-e", "/bin/true"]);
        let said = String::from_utf8_lossy(&refused.stderr).into_owned();

        assert!(!refused.status.success(), "{option}");
        assert!(said.contains(named), "{option}: {said}");
    }

    for (name, arguments) in [
        (
            "with",
            &["-o", "window.columns=50", "-o", "window.lines=10"][..],
        ),
        ("without", &[][..]),
    ] {
        let program = format!("stty size > $OUT/{name}");
        let mut whole = arguments.to_vec();

        whole.extend(["-e", "/bin/sh", "-c", &program]);

        let launched = hosted.launched_beside(&whole);

        assert!(
            launched.status.success(),
            "{}",
            String::from_utf8_lossy(&launched.stderr)
        );
    }

    hosted.wait_for_windows(1);

    assert_eq!(last_size(&first), Some((12, 60)));
    assert_eq!(
        hosted.wait_for("with", |size| size.ends_with('\n')),
        "10 50\n"
    );
    assert_eq!(
        hosted.wait_for("without", |size| size.ends_with('\n')),
        "16 70\n"
    );
}
