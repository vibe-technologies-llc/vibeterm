use vibeterm_core::Rgb;
use vibeterm_render::CursorPath;
use vibeterm_ui::{Rect, Shape, Tint};
use vibeterm_vt::{By, Point};

use crate::Stand;

const RECORDED: &[u8] = include_bytes!("../../vibeterm-vt/tests/recorded/claude-code.bytes");
const STEP: usize = 700;

#[test]
fn a_cell_shows_its_background_a_block_its_letter_and_a_cursor_its_own_colour() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write(
        "\x1b[48;2;10;200;30m \x1b[0m\x1b[38;2;200;10;30m█\x1b[0m \x1b[7m \x1b[0m".as_bytes(),
    );

    let pixels = stand.draw(&[]);
    let colours = stand.terminal.colours().clone();

    assert_eq!(stand.middle_of(&pixels, 0, 0), Rgb::new(10, 200, 30));
    assert_eq!(stand.middle_of(&pixels, 0, 1), Rgb::new(200, 10, 30));
    assert_eq!(stand.middle_of(&pixels, 0, 2), colours.background);
    assert_eq!(stand.middle_of(&pixels, 0, 3), colours.foreground);
    assert_eq!(stand.middle_of(&pixels, 0, 4), colours.cursor);
}

#[test]
fn a_selection_is_seen_and_gone_again() {
    let Some(mut stand) = Stand::found() else {
        return;
    };
    let at = |column| Point {
        line: 0,
        column,
        is_past_the_middle: false,
    };

    stand.write(b"\r\n");
    stand.terminal.select(By::Letter, at(2));
    stand.terminal.select_to(at(5));

    let selected = stand.draw(&[]);

    stand.terminal.select_nothing();

    let cleared = stand.draw(&[]);
    let background = stand.terminal.colours().background;

    assert_eq!(stand.middle_of(&selected, 0, 3), stand.selection);
    assert_eq!(stand.middle_of(&selected, 0, 6), background);
    assert_eq!(stand.middle_of(&cleared, 0, 3), background);
}

#[test]
fn a_session_drawn_as_it_changes_looks_as_it_does_drawn_whole() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    for (step, piece) in RECORDED.chunks(STEP).enumerate() {
        stand.write(piece);

        let as_it_changed = stand.draw(&[]);

        stand.renderer.draw_all_again();
        stand.view.look_again_at_all();

        assert!(as_it_changed == stand.draw(&[]), "step {step} differs");
    }
}

#[test]
fn a_picture_covers_its_cells_and_the_interface_covers_the_picture() {
    let Some(mut stand) = Stand::found() else {
        return;
    };
    let cover = Shape::Fill {
        rect: Rect::new(0.0, 0.0, 500.0, stand.cell.height.get() as f32 + 6.0),
        tint: Tint::solid(Rgb::new(1, 2, 3)),
        radius: 0.0,
    };

    stand.write(b"\x1b_Ga=T,f=24,s=1,v=1,c=4,r=3,C=1;/wAA\x1b\\");

    let bare = stand.draw(&[]);
    let covered = stand.draw(&[cover]);

    assert_eq!(stand.middle_of(&bare, 2, 3), Rgb::new(255, 0, 0));
    assert_eq!(
        stand.middle_of(&bare, 3, 3),
        stand.terminal.colours().background
    );
    assert_eq!(stand.middle_of(&covered, 0, 3), Rgb::new(1, 2, 3));
    assert_eq!(stand.middle_of(&covered, 2, 3), Rgb::new(255, 0, 0));
}

#[test]
fn a_screen_scrolled_by_part_of_a_line_shows_that_part_and_nothing_outside() {
    let Some(mut stand) = Stand::found() else {
        return;
    };
    let height = stand.cell.height.get();
    let red = Rgb::new(200, 10, 30);

    stand.write("\x1b[48;2;200;10;30m\x1b[2K\x1b[0m".as_bytes());
    stand.write("\r\n".repeat(12).as_bytes());

    let still = stand.draw(&[]);

    assert!(still.iter().all(|pixel| pixel[..3] != [200, 10, 30]));

    stand.terminal.scroll_finely(0.5);

    let between = stand.draw(&[]);
    let half = height / 2;
    let at = |down: u32| {
        let [red, green, blue, _] =
            between[((crate::INSET as u32 + down) * stand.size.0 + crate::INSET as u32) as usize];

        Rgb::new(red, green, blue)
    };
    let above = between[((crate::INSET as u32 - 1) * stand.size.0 + crate::INSET as u32) as usize];

    assert_eq!(at(0), red);
    assert_eq!(at(half - 1), red);
    assert_ne!(at(half + 1), red);
    assert_ne!(above[..3], [200, 10, 30]);
}

#[test]
fn a_cursor_on_its_way_is_smeared_between_where_it_was_and_where_it_is() {
    let Some(mut stand) = Stand::found() else {
        return;
    };
    let away = |cells: f32| -cells * stand.cell.width.get() as f32;
    let from = (away(8.0), 0.0);

    stand.write(b"\x1b[1;11H");

    let still = stand.draw(&[]);

    stand.cursor_path = Some(CursorPath {
        head: (0.0, 0.0),
        tail: from,
    });

    let moving = stand.draw(&[]);
    let colours = stand.terminal.colours().clone();

    assert_eq!(stand.middle_of(&still, 0, 6), colours.background);
    assert_ne!(stand.middle_of(&moving, 0, 6), colours.background);
    assert_eq!(stand.middle_of(&moving, 0, 10), colours.cursor);
    assert_eq!(stand.middle_of(&moving, 0, 12), colours.background);
    assert_eq!(stand.middle_of(&moving, 1, 6), colours.background);
}

#[test]
fn a_failed_command_is_marked_beside_its_prompt_and_nowhere_in_its_text() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write(b"\x1b[?25l");

    let bare = stand.draw(&[]);

    stand.write(b"\x1b]133;A\x07\r\n\x1b]133;C\x07\r\n\x1b]133;D;3\x07\x1b[H");

    let width = stand.size.0 as usize;
    let height = stand.cell.height.get() as usize;
    let inset = crate::INSET as usize;

    let marked = stand.draw(&[]);
    let differs = |x: usize, y: usize| marked[y * width + x] != bare[y * width + x];
    let in_the_margin = (inset..inset + height)
        .flat_map(|y| (0..inset).map(move |x| (x, y)))
        .filter(|(x, y)| differs(*x, *y))
        .count();
    let in_the_text = (inset..inset + height)
        .flat_map(|y| (inset..width / 2).map(move |x| (x, y)))
        .filter(|(x, y)| differs(*x, *y))
        .count();

    assert!(in_the_margin > 8, "{in_the_margin}");
    assert_eq!(in_the_text, 0);
}

#[test]
fn a_screen_on_its_way_is_shown_moved_and_only_where_there_is_room_for_it() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write(b"\x1b[?25l\x1b[41m    \x1b[0m\x1b[1;4H\x1b[2;1H\x1b[41m    ");

    let still = stand.draw(&[]);
    let ground = stand.terminal.colours().background;
    let red = stand.middle_of(&still, 0, 1);
    let cell = stand.cell;

    assert_ne!(red, ground);

    stand.moved = (3.0 * cell.width.get() as f32, 0.0);
    stand.shown = Some(Rect::new(
        0.0,
        0.0,
        stand.size.0 as f32,
        crate::INSET + cell.height.get() as f32,
    ));

    let moving = stand.draw(&[]);

    assert_eq!(stand.middle_of(&moving, 0, 1), ground);
    assert_eq!(stand.middle_of(&moving, 0, 5), red);
    assert_eq!(stand.middle_of(&moving, 1, 5), ground);

    stand.moved = (0.0, 0.0);
    stand.shown = None;
    stand.veil = 0.5;

    let veiled = stand.draw(&[]);

    assert_ne!(stand.middle_of(&veiled, 0, 1), red);
    assert_ne!(stand.middle_of(&veiled, 0, 1), ground);
}

#[test]
fn a_card_has_round_corners_on_the_floor_and_an_edge_lit_where_the_keys_go() {
    let Some(mut stand) = Stand::found() else {
        return;
    };
    let wear = stand.wear;
    let width = stand.size.0;

    let card = Rect::new(4.0, 4.0, width as f32 - 8.0, stand.size.1 as f32 - 8.0);
    let at = |pixels: &[[u8; 4]], x: u32, y: u32| {
        let [red, green, blue, _] = pixels[(y * width + x) as usize];

        Rgb::new(red, green, blue)
    };

    stand.write(b"\x1b[?25l");
    stand.carded = 1.0;
    stand.shown = Some(card);

    let resting = stand.draw(&[]);

    assert_eq!(at(&resting, 1, 1), wear.floor);
    assert_eq!(at(&resting, 5, 5), wear.floor);
    assert_eq!(at(&resting, width / 2, 4), wear.line);
    assert_eq!(at(&resting, width / 2, 8), wear.ground);

    stand.lit = 1.0;

    let lit = stand.draw(&[]);

    assert_eq!(at(&lit, width / 2, 4), wear.accent);
    assert_eq!(at(&lit, 5, 5), wear.floor);
}

#[test]
fn an_inverse_cell_is_seen_on_an_inverse_screen_too() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write(b"\x1b[?5h\x1b[7m \x1b[m ");

    let pixels = stand.draw(&[]);
    let colours = &stand.view.colours;

    assert_eq!(stand.middle_of(&pixels, 0, 0), colours.background);
    assert_eq!(stand.middle_of(&pixels, 0, 1), colours.foreground);
}

#[test]
fn a_cursor_as_light_as_the_letters_is_seen_on_an_inverse_cell() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write(b"\x1b]12;rgb:ff/ff/ff\x07\x1b]10;rgb:ff/ff/ff\x07\x1b[7m  \x1b[1;1H");

    let pixels = stand.draw(&[]);

    assert_ne!(
        stand.middle_of(&pixels, 0, 0),
        stand.middle_of(&pixels, 0, 1)
    );
}

#[test]
fn the_ground_of_a_full_screen_program_goes_on_to_the_edge_of_the_pane_and_its_bars_do_not() {
    const PAPER: Rgb = Rgb::new(40, 44, 52);
    const BAR: Rgb = Rgb::new(200, 10, 30);

    let Some(mut stand) = Stand::found() else {
        return;
    };
    let ground = stand.terminal.colours().background;
    let (width, height) = stand.size;
    let at = |pixels: &[[u8; 4]], x: u32, y: u32| {
        let [red, green, blue, _] = pixels[(y * width + x) as usize];

        Rgb::new(red, green, blue)
    };
    let painted = b"\x1b[?25l\x1b[48;2;40;44;52m\x1b[2J\x1b[99;1H\x1b[48;2;200;10;30m\x1b[2K";

    stand.write(painted);

    let on_the_first_screen = stand.draw(&[]);

    assert_eq!(at(&on_the_first_screen, 1, 1), ground);

    stand.write(b"\x1b[m\x1b[?1049h");
    stand.write(painted);
    stand.write(b"\x1b[2;1H\x1b[48;2;1;2;3m \x1b[m");

    let pixels = stand.draw(&[]);
    let second_row = crate::INSET as u32 + stand.cell.height.get() * 3 / 2;

    for (x, y) in [(1, 1), (width - 2, 1), (1, height / 2), (width / 2, 1)] {
        assert_eq!(at(&pixels, x, y), PAPER, "{x} {y}");
    }

    for (x, y) in [
        (1, height - 2),
        (width - 2, height - 2),
        (width / 2, height - 2),
    ] {
        assert_eq!(at(&pixels, x, y), PAPER, "{x} {y}");
    }

    assert_eq!(at(&pixels, 1, second_row), PAPER);
    assert_eq!(stand.middle_of(&pixels, 1, 0), Rgb::new(1, 2, 3));
    assert_eq!(stand.middle_of(&pixels, u32::from(crate::ROWS) - 1, 1), BAR);

    stand.write(b"\x1b[m\x1b[2J\x1b[99;1H\x1b[48;2;200;10;30mF1Help\x1b[K");

    let with_a_bar_of_keys = stand.draw(&[]);

    assert_eq!(at(&with_a_bar_of_keys, width / 2, height - 2), ground);

    stand.write(b"\x1b[m\x1b[?1049l");

    let left_again = stand.draw(&[]);

    assert_eq!(at(&left_again, 1, 1), ground);
}

#[test]
fn a_card_keeps_its_round_corners_around_a_program_that_paints_them() {
    const PAPER: Rgb = Rgb::new(40, 44, 52);

    let Some(mut stand) = Stand::found() else {
        return;
    };
    let wear = stand.wear;
    let width = stand.size.0;
    let at = |pixels: &[[u8; 4]], x: u32, y: u32| {
        let [red, green, blue, _] = pixels[(y * width + x) as usize];

        Rgb::new(red, green, blue)
    };

    stand.write(b"\x1b[?1049h\x1b[?25l\x1b[48;2;40;44;52m\x1b[2J");
    stand.carded = 1.0;

    let pixels = stand.draw(&[]);

    assert_eq!(at(&pixels, 0, 0), wear.floor);
    assert_eq!(at(&pixels, width - 1, 0), wear.floor);
    assert_eq!(at(&pixels, 4, 4), PAPER);
}

#[test]
fn composed_text_longer_than_the_row_paints_nothing_outside_the_cells() {
    let Some(mut stand) = Stand::found() else {
        return;
    };
    let width = stand.size.0 as usize;
    let height = stand.cell.height.get() as usize;
    let inset = crate::INSET as usize;

    let cells_end = inset + usize::from(crate::COLUMNS) * stand.cell.width.get() as usize;

    let bare = stand.draw(&[]);

    stand.composing = "e\u{0301}あ".repeat(30);

    let composed = stand.draw(&[]);
    let differs = |x: usize, y: usize| composed[y * width + x] != bare[y * width + x];
    let inside = (inset..inset + height)
        .flat_map(|y| (inset..cells_end).map(move |x| (x, y)))
        .filter(|(x, y)| differs(*x, *y))
        .count();
    let outside_right = (inset..inset + height)
        .flat_map(|y| (cells_end..width).map(move |x| (x, y)))
        .filter(|(x, y)| differs(*x, *y))
        .count();
    let outside_left = (inset..inset + height)
        .flat_map(|y| (0..inset).map(move |x| (x, y)))
        .filter(|(x, y)| differs(*x, *y))
        .count();

    assert!(inside > 0);
    assert_eq!(outside_right, 0);
    assert_eq!(outside_left, 0);
}

#[test]
fn panes_typing_in_all_wear_their_own_edge_colour_and_signs() {
    use vibeterm_render::{CursorLook, Marks, Scene, Screen, interface_measure};
    use vibeterm_ui::{
        Chrome, ChromeLook, Pane, PaneBar, Panes, Side, Sketch, Tab, Tabs, in_cards,
    };
    use vibeterm_vk::Painted;

    let Some(mut stand) = Stand::found() else {
        return;
    };

    let size = (720u32, 360u32);
    let whole = Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
    let measure = interface_measure(&stand.hand);
    let wear = stand.wear;
    let look = ChromeLook {
        can_minimize: true,
        can_maximize: true,
        is_maximized: false,
        is_active: true,
        has_the_settings: false,
        is_in_the_settings: false,
        has_cards: true,
        tells_hosts: true,
        tells_progress: true,
        ..ChromeLook::default()
    };

    let mut tab = Tab::of(Pane::new("fish ~/api".to_owned()));

    let left = tab.focused();
    let other = Tab::of(Pane::new("sudo vim".to_owned()));
    let right = other.focused();

    tab.join(other, left, Side::Right);
    tab.focus(left);

    stand.write(b"$ echo hello\r\nhello");
    stand.terminal.look(&mut stand.view, None);

    let mut render = |types_in_all: bool, hearing: &[vibeterm_ui::PaneId]| {
        tab.types_in_all = types_in_all;

        let tabs = Tabs::with(tab.clone());
        let chrome = Chrome::laid_out(&tabs, whole, &measure, look);
        let parted = in_cards(tab.split(), chrome.body, (0.0, 0.0), &measure);
        let bars: Vec<PaneBar> = parted
            .panes
            .iter()
            .map(|(pane, rect)| PaneBar::over(*pane, *rect, 16.0, &measure))
            .collect();
        let mut sketch = Sketch::new(&wear, &measure);

        Panes {
            tab: &tab,
            bars: &bars,
            dividers: &parted.dividers,
            pointed: None,
            pulled: None,
            is_active: true,
            hearing,
            tells_hosts: true,
            tells_progress: true,
        }
        .draw(&mut sketch);
        chrome.draw(&tabs, None, look, &mut sketch);

        let screens: Vec<Screen<'_>> = parted
            .panes
            .iter()
            .map(|(pane, rect)| {
                let above = bars[0].rect.height;
                let body = Rect::new(
                    rect.x + 2.0,
                    rect.y + above,
                    (rect.width - 4.0).max(1.0),
                    (rect.height - above - 2.0).max(1.0),
                );
                let is_hearing = tab.is_typing_in_all() && hearing.contains(pane);

                Screen {
                    view: &stand.view,
                    on: body.inset(8.0),
                    within: body,
                    shown: *rect,
                    moved: (0.0, 0.0),
                    veil: 0.0,
                    dim: 0.0,
                    lit: if *pane == left { 1.0 } else { 0.0 },
                    together: if is_hearing { 1.0 } else { 0.0 },
                    is_over: false,
                    cursor: if *pane == left {
                        CursorLook::Solid
                    } else {
                        CursorLook::Hollow
                    },
                    cursor_path: None,
                    marks: Some(Marks { margin: 8.0 }),
                    composing: "",
                }
            })
            .collect();

        let painted = stand
            .renderer
            .paint(&Scene {
                size,
                window: whole,
                radius: 0.0,
                shadow: 0.0,
                opacity: 1.0,
                carded: 1.0,
                wear: &wear,
                screens: &screens,
                shapes: &sketch.shapes,
            })
            .unwrap();
        let pixels = stand
            .renderer
            .painter()
            .read_back()
            .unwrap()
            .as_chunks::<4>()
            .0
            .to_vec();

        assert_eq!(painted, Painted::Shown);
        assert_eq!(stand.renderer.painter().complaints(), Vec::<String>::new());

        (pixels, parted.panes)
    };

    let has_colour_on_edge = |pixels: &[[u8; 4]], rect: Rect, wanted: Rgb| {
        let x = rect.x.round() as u32;
        let top = (rect.y + 40.0).round() as u32;
        let bottom = (rect.bottom() - 40.0).round() as u32;

        (top..bottom).any(|y| {
            (x..x + 3).any(|px| {
                let [r, g, b, _] = pixels[(y * size.0 + px) as usize];

                Rgb::new(r, g, b) == wanted
            })
        })
    };

    let (off, rects) = render(false, &[]);
    let (on, _) = render(true, &[left, right]);
    let (one_out, _) = render(true, &[left]);

    let left_rect = rects[0].1;
    let right_rect = rects[1].1;

    assert!(has_colour_on_edge(&off, left_rect, wear.accent));
    assert!(!has_colour_on_edge(&off, left_rect, wear.together));
    assert!(!has_colour_on_edge(&off, right_rect, wear.together));

    assert!(has_colour_on_edge(&on, left_rect, wear.together));
    assert!(has_colour_on_edge(&on, right_rect, wear.together));

    assert!(has_colour_on_edge(&one_out, left_rect, wear.together));
    assert!(!has_colour_on_edge(&one_out, right_rect, wear.together));
}

fn base64_encoded(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);

    for chunk in bytes.chunks(3) {
        let first = u32::from(chunk[0]);
        let second = u32::from(chunk.get(1).copied().unwrap_or(0));
        let third = u32::from(chunk.get(2).copied().unwrap_or(0));

        let bits = (first << 16) | (second << 8) | third;

        out.push(TABLE[((bits >> 18) & 63) as usize] as char);
        out.push(TABLE[((bits >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((bits >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(bits & 63) as usize] as char
        } else {
            '='
        });
    }

    out
}

fn kitty_rgba(width: u32, height: u32, columns: u32, rows: u32, rgba: &[u8]) -> Vec<u8> {
    format!(
        "\x1b_Ga=T,f=32,s={width},v={height},c={columns},r={rows},C=1;{}\x1b\\",
        base64_encoded(rgba)
    )
    .into_bytes()
}

fn linear_blend(foreground: [u8; 4], background: Rgb) -> Rgb {
    let to_linear = |byte: u8| {
        let value = f64::from(byte) / 255.0;

        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    let from_linear = |value: f64| {
        let encoded = if value <= 0.0031308 {
            value * 12.92
        } else {
            1.055 * value.powf(1.0 / 2.4) - 0.055
        };

        (encoded.clamp(0.0, 1.0) * 255.0).round() as u8
    };
    let alpha = f64::from(foreground[3]) / 255.0;

    let channel =
        |over, under| from_linear(to_linear(over) * alpha + to_linear(under) * (1.0 - alpha));

    Rgb::new(
        channel(foreground[0], background.red),
        channel(foreground[1], background.green),
        channel(foreground[2], background.blue),
    )
}

fn darkest_channel_in_cells(
    stand: &Stand,
    pixels: &[[u8; 4]],
    start: (u32, u32),
    span: (u32, u32),
) -> u8 {
    let inset = crate::INSET as u32;
    let cell_width = stand.cell.width.get();
    let cell_height = stand.cell.height.get();

    let left = inset + start.0 * cell_width;
    let top = inset + start.1 * cell_height;
    let right = left + span.0 * cell_width;
    let bottom = top + span.1 * cell_height;

    (top..bottom)
        .flat_map(|y| (left..right).map(move |x| pixels[(y * stand.size.0 + x) as usize]))
        .map(|pixel| pixel[0].min(pixel[1]).min(pixel[2]))
        .min()
        .unwrap()
}

#[test]
fn a_shrunk_picture_with_clear_black_beside_bright_has_no_dark_fringe() {
    const BRIGHT: u8 = 240;

    let Some(mut stand) = Stand::found() else {
        return;
    };
    let side = 128u32;
    let mut rgba = Vec::with_capacity((side * side * 4) as usize);

    for _ in 0..side {
        for column in 0..side {
            let pixel = if column < side / 3 {
                [0, 0, 0, 0]
            } else {
                [BRIGHT, BRIGHT, BRIGHT, 255]
            };

            rgba.extend_from_slice(&pixel);
        }
    }

    stand.write(b"\x1b[?25l\x1b[48;2;240;240;240m\x1b[2J\x1b[H");
    stand.write(&kitty_rgba(side, side, 1, 1, &rgba));

    let pixels = stand.draw(&[]);
    let darkest = darkest_channel_in_cells(&stand, &pixels, (0, 0), (1, 1));

    assert!(darkest >= BRIGHT - 2, "darkest channel was {darkest}");
}

#[test]
fn a_magnified_picture_edge_with_clear_black_beside_bright_has_no_dark_fringe() {
    const BRIGHT: u8 = 240;

    let Some(mut stand) = Stand::found() else {
        return;
    };
    let rgba = [0, 0, 0, 0, BRIGHT, BRIGHT, BRIGHT, 255];

    stand.write(b"\x1b[?25l\x1b[48;2;240;240;240m\x1b[2J\x1b[H");
    stand.write(&kitty_rgba(2, 1, 6, 2, &rgba));

    let pixels = stand.draw(&[]);
    let darkest = darkest_channel_in_cells(&stand, &pixels, (0, 0), (6, 2));

    assert!(darkest >= BRIGHT - 2, "darkest channel was {darkest}");
}

#[test]
fn a_half_translucent_picture_blends_in_linear_light() {
    let Some(mut stand) = Stand::found() else {
        return;
    };
    let ground = Rgb::new(40, 160, 220);
    let over = [220, 100, 40, 128];

    let expected = linear_blend(over, ground);
    let rgba = over.repeat(4);

    stand.write(b"\x1b[?25l\x1b[48;2;40;160;220m\x1b[2J\x1b[H");
    stand.write(&kitty_rgba(2, 2, 4, 3, &rgba));

    let pixels = stand.draw(&[]);
    let shown = stand.middle_of(&pixels, 1, 1);

    assert!(
        shown.red.abs_diff(expected.red) <= 1,
        "{shown} vs {expected}"
    );
    assert!(
        shown.green.abs_diff(expected.green) <= 1,
        "{shown} vs {expected}"
    );
    assert!(
        shown.blue.abs_diff(expected.blue) <= 1,
        "{shown} vs {expected}"
    );
}

#[test]
fn an_opaque_picture_comes_out_unchanged() {
    let Some(mut stand) = Stand::found() else {
        return;
    };
    let colours = [
        Rgb::new(255, 0, 0),
        Rgb::new(12, 134, 210),
        Rgb::new(18, 22, 28),
        Rgb::new(250, 240, 10),
    ];

    stand.write(b"\x1b[?25l\x1b[2J");

    for (index, colour) in colours.into_iter().enumerate() {
        let column = index as u32 * 3 + 1;
        let rgba = [colour.red, colour.green, colour.blue, 255];

        stand.write(format!("\x1b[1;{column}H").as_bytes());
        stand.write(&kitty_rgba(1, 1, 2, 2, &rgba));
    }

    let pixels = stand.draw(&[]);

    for (index, colour) in colours.into_iter().enumerate() {
        assert_eq!(stand.middle_of(&pixels, 0, index as u32 * 3), colour);
    }
}

#[test]
fn a_block_cursor_on_a_placeholder_draws_no_letter_there() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write("\u{10eeee}\x1b[1;1H".as_bytes());

    let pixels = stand.draw(&[]);
    let cursor = stand.terminal.colours().cursor;
    let inset = crate::INSET as u32;

    for y in inset..inset + stand.cell.height.get() {
        for x in inset..inset + stand.cell.width.get() {
            let [red, green, blue, _] = pixels[(y * stand.size.0 + x) as usize];

            assert_eq!(Rgb::new(red, green, blue), cursor, "{x} {y}");
        }
    }
}

#[test]
fn the_padding_of_a_see_through_window_is_as_see_through_as_its_cells() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.opacity = 0.5;
    stand.write(b"\x1b[?1049h\x1b[?25l\x1b[2J");

    for row in 1..=crate::ROWS {
        stand.write(format!("\x1b[{row};1H\x1b[48;2;40;44;52m          \x1b[m").as_bytes());
    }

    let pixels = stand.draw(&[]);
    let (width, height) = stand.size;

    let alpha = |x: u32, y: u32| pixels[(y * width + x) as usize][3];
    let colour = |x: u32, y: u32| {
        let [red, green, blue, _] = pixels[(y * width + x) as usize];

        Rgb::new(red, green, blue)
    };

    let inside = crate::INSET as u32 + 1;
    let beside = |column: u32| crate::INSET as u32 + column * stand.cell.width.get() + 1;

    let ground_alpha = alpha(beside(20), inside);

    assert!(ground_alpha < 200);
    assert_eq!(colour(1, inside), Rgb::new(40, 44, 52));
    assert_eq!(alpha(1, inside), 255);
    assert_eq!(alpha(1, 1), 255);
    assert_eq!(alpha(beside(20), 1), ground_alpha);
    assert_eq!(alpha(width - 2, inside), ground_alpha);
    assert_eq!(alpha(width - 2, 1), ground_alpha);
    assert_eq!(alpha(width - 2, height - 2), ground_alpha);
    assert_eq!(alpha(beside(20), height - 2), ground_alpha);
}

#[test]
fn a_see_through_card_with_a_ground_of_its_own_is_painted_once() {
    let Some(mut stand) = Stand::found() else {
        return;
    };
    let width = stand.size.0;

    let card = Rect::new(4.0, 4.0, width as f32 - 8.0, stand.size.1 as f32 - 8.0);

    stand.opacity = 0.5;
    stand.carded = 1.0;
    stand.shown = Some(card);
    stand.write(b"\x1b[?25l\x1b]11;rgb:28/2c/34\x07");

    let pixels = stand.draw(&[]);
    let at = |x: u32, y: u32| pixels[(y * width + x) as usize];
    let floor = at(1, 1);
    let in_the_card = at(width / 2, stand.size.1 / 2);

    assert!(floor[3] < 200);
    assert_eq!(in_the_card[3], floor[3]);
    assert_eq!(at(width / 2, 1), floor);
    assert_eq!(at(1, stand.size.1 / 2), floor);
    assert_eq!(at(4, 4), floor);
}

#[test]
fn a_scene_of_more_glyphs_than_the_atlas_holds_shows_no_wrong_letters_and_stops_asking() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    let others: String = ('\u{410}'..='\u{45f}').collect();
    let letters: String = ('!'..='~').chain('\u{c0}'..='\u{17f}').collect();

    stand.write_in_a_larger_hand(300.0);
    stand.write(b"\x1b[?25l");
    stand.write(others.as_bytes());

    let _ = stand.draw(&[]);

    stand.write(b"\x1b[2J\x1b[H");
    stand.write(letters.as_bytes());

    let mut asked = Vec::new();
    let mut crowded = Vec::new();

    for _ in 0..8 {
        crowded.push(stand.draw(&[]));
        asked.push(stand.renderer.wants_another_frame());
    }

    stand.write(b"\x1b[2J\x1b[H");

    let bare = stand.draw(&[]);
    let asked_after_a_clearing = stand.renderer.wants_another_frame();

    stand.write(&letters.as_bytes()[..3]);
    stand.write_in_a_larger_hand(300.0);

    let alone = stand.draw_whole(&[]);

    stand.write(letters.as_bytes());

    let _ = stand.draw(&[]);
    let asked_of_another_crowd = stand.renderer.wants_another_frame();

    for frame in &crowded {
        let is_wrong = frame
            .iter()
            .zip(&alone)
            .zip(&bare)
            .any(|((pixel, alone), bare)| pixel != alone && pixel != bare);

        assert!(!is_wrong);
    }

    assert!(alone != bare);
    assert_eq!(asked[..2], [true, true]);
    assert_eq!(asked[4..], [false; 4]);
    assert!(!asked_after_a_clearing);
    assert!(asked_of_another_crowd);
}

#[test]
fn a_picture_past_the_most_is_drawn_once_those_no_longer_seen_are_let_go() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write(b"\x1b[?25l");

    for _ in 0..512 {
        stand.write(b"\x1b_Ga=T,f=24,s=1,v=1,c=1,r=1,C=1;/wAA\x1b\\");
    }

    let _ = stand.draw(&[]);

    stand.write(b"\x1b_Ga=d\x1b\\");
    stand.write(b"\x1b_Ga=T,f=24,s=1,v=1,c=4,r=3,C=1;AP8A\x1b\\");

    let pixels = stand.draw(&[]);

    assert_eq!(stand.middle_of(&pixels, 2, 3), Rgb::new(0, 255, 0));
}

#[test]
fn a_picture_in_sight_is_not_let_go_of_for_one_drawn_before_it() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write(b"\x1b[?25l");

    for _ in 0..511 {
        stand.write(b"\x1b_Ga=T,f=24,s=1,v=1,c=1,r=1,C=1;/wAA\x1b\\");
    }

    stand.write(b"\x1b[6;6H\x1b_Ga=T,f=24,s=1,v=1,c=1,r=1,C=1;AP8A\x1b\\");

    let _ = stand.draw(&[]);

    stand.write(b"\x1b[9;9H\x1b_Ga=T,f=24,s=1,v=1,c=1,r=1,C=1,z=-1;AAD/\x1b\\");

    let pixels = stand.draw(&[]);

    assert_eq!(stand.middle_of(&pixels, 5, 5), Rgb::new(0, 255, 0));
}

#[test]
fn a_selected_cell_uses_its_panes_own_selection_colours_and_not_anothers() {
    use std::num::NonZeroU16;

    use vibeterm_core::GridSize;
    use vibeterm_render::{CursorLook, Scene, Screen};
    use vibeterm_vk::Painted;
    use vibeterm_vt::{CursorShape, Settings, Terminal, View};

    let Some(mut stand) = Stand::found() else {
        return;
    };

    let half = GridSize {
        columns: NonZeroU16::new(16).unwrap(),
        rows: NonZeroU16::new(6).unwrap(),
    };
    let settings = Settings {
        size: half,
        cell: stand.cell,
        scrollback_lines: 10,
        cursor: CursorShape::Block,
        cursor_blinks: false,
    };
    let theme_colours = stand.terminal.colours().clone();
    let theme_selection = theme_colours.selection_background;

    let mut left = Terminal::new(settings, theme_colours.clone());
    let mut right = Terminal::new(settings, theme_colours);
    let mut left_view = View::new(half, stand.cell);
    let mut right_view = View::new(half, stand.cell);

    let custom_back = Rgb::new(0x10, 0x60, 0xb0);
    let custom_fore = Rgb::new(0xf0, 0xe0, 0x10);
    let updated_back = Rgb::new(0x20, 0xa0, 0x40);
    let start = Point {
        line: 0,
        column: 0,
        is_past_the_middle: false,
    };
    let end = Point {
        line: 0,
        column: 4,
        is_past_the_middle: false,
    };

    left.read("\x1b[?25l \u{2588}  \x1b]17;#1060b0\x07\x1b]19;#f0e010\x07".as_bytes());
    right.read("\x1b[?25l \u{2588}  ".as_bytes());
    left.select(By::Letter, start);
    left.select_to(end);
    right.select(By::Letter, start);
    right.select_to(end);

    let whole = Rect::new(0.0, 0.0, stand.size.0 as f32, stand.size.1 as f32);
    let left_on = Rect::new(
        6.0,
        6.0,
        f32::from(half.columns.get()) * stand.cell.width.get() as f32,
        f32::from(half.rows.get()) * stand.cell.height.get() as f32,
    );
    let right_on = Rect::new(left_on.right() + 12.0, 6.0, left_on.width, left_on.height);

    let mut draw_both = |left: &mut Terminal, right: &mut Terminal| -> Vec<[u8; 4]> {
        left.look(&mut left_view, None);
        right.look(&mut right_view, None);

        let screens = [
            Screen {
                view: &left_view,
                on: left_on,
                within: left_on,
                shown: left_on,
                moved: (0.0, 0.0),
                veil: 0.0,
                dim: 0.0,
                lit: 1.0,
                together: 0.0,
                is_over: false,
                cursor: CursorLook::Hidden,
                cursor_path: None,
                marks: None,
                composing: "",
            },
            Screen {
                view: &right_view,
                on: right_on,
                within: right_on,
                shown: right_on,
                moved: (0.0, 0.0),
                veil: 0.0,
                dim: 0.0,
                lit: 0.0,
                together: 0.0,
                is_over: false,
                cursor: CursorLook::Hidden,
                cursor_path: None,
                marks: None,
                composing: "",
            },
        ];
        let painted = stand
            .renderer
            .paint(&Scene {
                size: stand.size,
                window: whole,
                radius: 0.0,
                shadow: 0.0,
                opacity: 1.0,
                carded: 0.0,
                wear: &stand.wear,
                screens: &screens,
                shapes: &[],
            })
            .unwrap();
        let pixels = stand
            .renderer
            .painter()
            .read_back()
            .unwrap()
            .as_chunks::<4>()
            .0
            .to_vec();

        assert_eq!(painted, Painted::Shown);
        assert_eq!(stand.renderer.painter().complaints(), Vec::<String>::new());

        pixels
    };

    let cell_middle = |pixels: &[[u8; 4]], origin: Rect, column: u32| -> Rgb {
        let x = origin.x as u32 + column * stand.cell.width.get() + stand.cell.width.get() / 2;
        let y = origin.y as u32 + stand.cell.height.get() / 2;

        let [red, green, blue, _] = pixels[(y * stand.size.0 + x) as usize];

        Rgb::new(red, green, blue)
    };

    let first = draw_both(&mut left, &mut right);

    assert_eq!(cell_middle(&first, left_on, 0), custom_back);
    assert_eq!(cell_middle(&first, left_on, 1), custom_fore);
    assert_eq!(cell_middle(&first, right_on, 0), theme_selection);
    assert_ne!(cell_middle(&first, right_on, 1), custom_fore);

    left.read(b"\x1b]17;#20a040\x07");

    let second = draw_both(&mut left, &mut right);

    assert_eq!(cell_middle(&second, left_on, 0), updated_back);
    assert_eq!(cell_middle(&second, left_on, 1), custom_fore);
    assert_eq!(cell_middle(&second, right_on, 0), theme_selection);
}
