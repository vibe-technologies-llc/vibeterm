use vibeterm_core::Rgb;
use vibeterm_render::Error;
use vibeterm_ui::{Rect, Shape, Tint};
use vibeterm_vk::{Fault, Op};

use crate::Stand;

const RED_PICTURE: &[u8] = b"\x1b_Ga=T,f=24,s=1,v=1,c=4,r=3,C=1;/wAA\x1b\\";

#[test]
fn want_of_memory_while_growing_the_quad_buffer_costs_only_that_frame() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write(b"before");

    let _ = stand.draw(&[]);
    let extra = stand.renderer.painter().room_for_quads() + 64;
    let shapes = vec![
        Shape::Fill {
            rect: Rect::new(0.0, 0.0, 2.0, 2.0),
            tint: Tint::solid(Rgb::new(40, 80, 120)),
            radius: 0.0,
        };
        extra
    ];

    stand.write(b"\r\nafter the fault");
    stand
        .renderer
        .painter()
        .fail_next(Op::CreatingABuffer, Fault::OutOfMemory);

    let failed = stand.try_draw(&shapes).unwrap_err();

    assert!(matches!(failed, Error::Vulkan(error) if error.costs_a_frame()));

    let recovered = stand.draw(&shapes);
    let whole = stand.draw_whole(&shapes);

    assert!(recovered == whole);
}

#[test]
fn want_of_memory_while_sending_staged_pixels_keeps_them_for_the_next_frame() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.renderer.painter().resize(stand.size).unwrap();
    stand.write(b"hello world\r\n");
    stand.write(RED_PICTURE);
    stand
        .renderer
        .painter()
        .fail_next(Op::CreatingABuffer, Fault::OutOfMemory);

    let failed = stand.try_draw(&[]).unwrap_err();

    assert!(matches!(failed, Error::Vulkan(error) if error.costs_a_frame()));

    let recovered = stand.draw(&[]);
    let whole = stand.draw_whole(&[]);

    assert!(recovered == whole);
    assert_eq!(stand.middle_of(&recovered, 2, 3), Rgb::new(255, 0, 0));
}

#[test]
fn want_of_memory_while_adding_a_picture_passes_over_it_until_the_next_frame() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    let _ = stand.draw(&[]);

    stand.write(RED_PICTURE);
    stand
        .renderer
        .painter()
        .fail_next(Op::CreatingAPicture, Fault::OutOfMemory);

    let without = stand.draw(&[]);
    let background = stand.terminal.colours().background;

    assert_eq!(stand.middle_of(&without, 2, 3), background);

    let recovered = stand.draw(&[]);
    let whole = stand.draw_whole(&[]);

    assert!(recovered == whole);
    assert_eq!(stand.middle_of(&recovered, 2, 3), Rgb::new(255, 0, 0));
}

#[test]
fn want_of_memory_while_resizing_leaves_the_painter_whole_for_the_next_frame() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write(b"before resize");

    let _ = stand.draw(&[]);

    stand.write(b"\r\nafter resize");
    stand.size = (stand.size.0 + 32, stand.size.1 + 16);
    stand
        .renderer
        .painter()
        .fail_next(Op::CreatingTheSwapchain, Fault::OutOfMemory);

    let failed = stand.try_draw(&[]).unwrap_err();

    assert!(matches!(failed, Error::Vulkan(error) if error.costs_a_frame()));

    let recovered = stand.draw(&[]);
    let whole = stand.draw_whole(&[]);

    assert!(recovered == whole);
}

#[test]
fn a_lost_device_while_drawing_is_mended_by_a_new_renderer() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write(b"first line\r\n");
    stand.write(RED_PICTURE);

    let _ = stand.draw(&[]);

    stand.write(b"\x1b[4;1Hafter device loss");
    stand
        .renderer
        .painter()
        .fail_next(Op::Submitting, Fault::DeviceLost);

    let lost = stand.try_draw(&[]).unwrap_err();

    assert!(matches!(lost, Error::Vulkan(error) if error.is_mended_by_a_new_device()));

    stand
        .renderer
        .painter()
        .fail_next(Op::Recording, Fault::OutOfMemory);

    let recording = stand.try_draw(&[]).unwrap_err();

    assert!(matches!(recording, Error::Vulkan(error) if error.is_mended_by_a_new_device()));

    stand.rebuild();

    let recovered = stand.draw(&[]);
    let whole = stand.draw_whole(&[]);

    assert!(recovered == whole);
    assert_eq!(stand.middle_of(&recovered, 2, 3), Rgb::new(255, 0, 0));
}

#[test]
fn unseen_pictures_are_dropped_when_asked_while_seen_ones_stay() {
    let Some(mut stand) = Stand::found() else {
        return;
    };

    stand.write(RED_PICTURE);

    let _ = stand.draw(&[]);

    stand.write(b"\x1b_Ga=d\x1b\\");
    stand.write(b"\x1b_Ga=T,f=24,s=1,v=1,c=4,r=3,C=1;AP8A\x1b\\");

    let _ = stand.draw(&[]);

    stand.renderer.drop_unseen_pictures().unwrap();

    let kept = stand.draw(&[]);
    let whole = stand.draw_whole(&[]);

    assert!(kept == whole);
    assert_eq!(stand.middle_of(&kept, 2, 3), Rgb::new(0, 255, 0));
}
