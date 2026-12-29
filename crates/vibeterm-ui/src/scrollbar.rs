use crate::{Rect, Sketch};

pub fn draw_position(
    within: Rect,
    lines_above: usize,
    lines_kept: usize,
    rows: usize,
    on: &mut Sketch<'_>,
) {
    let whole = (lines_kept + rows).max(1) as f32;
    let width = on.of(5.0);
    let height = (within.height * rows as f32 / whole).max(on.of(24.0));
    let share = 1.0 - lines_above as f32 / lines_kept.max(1) as f32;
    let top = within.y + (within.height - height) * share;

    on.faded(
        Rect::new(
            (within.right() - width - on.of(2.0)).round(),
            top.round(),
            width,
            height.round(),
        ),
        on.wear.faint,
        0.6,
        width / 2.0,
    );
}
