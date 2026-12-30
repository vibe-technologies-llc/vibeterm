use super::page::{Families, SEEK};
use crate::{
    Entrance, Icon, Ink, Measure, Rect, Shape, Sketch, TextField, Tint, Wear, overlay::draw_field,
};

const ROW: f32 = 32.0;
const ROWS: usize = 8;
const WIDE: f32 = 300.0;
const AROUND: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Listed {
    pub whole: Rect,
    pub search: Rect,
    pub rows: Families,
}

pub struct Open {
    pub place: usize,
    pub count: usize,
    pub all: usize,
    pub at: usize,
    pub scrolled: Option<f32>,
}

impl Listed {
    pub fn beside(control: Rect, body: Rect, open: &Open, measure: &Measure) -> Self {
        let around = measure.of(AROUND);
        let away = measure.of(5.0);
        let tall = measure.of(ROW).max(measure.plain.height);
        let search = measure.of(SEEK).max(measure.plain.height);

        let framing = search + 3.0 * around;
        let wanted = framing + tall * open.all.clamp(1, ROWS) as f32;
        let width = control.width.max(measure.of(WIDE));

        let below = control.bottom() + away;

        let room_below = body.bottom() - below;
        let room_above = control.y - away - body.y;

        let is_below = wanted <= room_below || (wanted > room_above && room_below >= room_above);
        let room = if is_below { room_below } else { room_above };

        let height = wanted.min(room.max(framing + tall)).min(body.height);
        let from = if is_below {
            below
        } else {
            control.y - away - height
        };

        let top = from.min(body.bottom() - height).max(body.y);
        let shown = (height - framing).max(0.0);
        let left = (control.right() - width).max(body.x + around);

        let whole = Rect::new(left, top, width, height);
        let search = Rect::new(left + around, top + around, width - 2.0 * around, search);

        let within = Rect::new(search.x, search.bottom() + around, search.width, shown);

        Self {
            whole,
            search,
            rows: Families::beside(
                open.place,
                (open.count, open.at),
                (within, tall),
                open.scrolled,
            ),
        }
    }
}

pub struct Sought<'a> {
    pub typed: &'a TextField,
    pub unless_typed: &'a str,
    pub count: usize,
    pub has_the_keys: bool,
}

pub fn draw_search(rect: Rect, sought: &Sought<'_>, ground: Wear, on: &mut Sketch<'_>) {
    let radius = on.of(8.0);
    let aside = on.of(10.0);
    let behind = ground.raised;
    let edge = if sought.has_the_keys {
        ground.accent_ink
    } else {
        ground.line
    };

    on.fill(rect, behind, radius);
    on.border(rect, edge, radius, on.thin());

    let icon = Rect::new(rect.x + aside, rect.y, on.of(14.0), rect.height);
    let left = icon.right() + on.of(8.0);
    let told = Rect {
        x: left,
        width: (rect.right() - aside - left).max(0.0),
        ..rect
    };

    on.icon_within(icon, 14.0, Icon::Search, ground.faint, behind);

    let count = on.right(
        told,
        &sought.count.to_string(),
        Ink::of(ground.faint, behind).small(),
    );

    draw_field(
        sought.typed,
        Rect {
            width: (told.width - count - aside).max(0.0),
            ..told
        },
        sought.unless_typed,
        sought.has_the_keys,
        behind,
        on,
    );
}

pub struct Choices<'a> {
    pub families: &'a [&'a String],
    pub chosen: &'a str,
    pub at: Option<usize>,
    pub pointed: Option<usize>,
}

pub fn draw_choices(rows: &Families, choices: &Choices<'_>, ground: Wear, on: &mut Sketch<'_>) {
    let radius = on.of(7.0);
    let aside = on.of(10.0);
    let check = on.of(14.0);
    let outer = on.clip_within(rows.within);

    if choices.families.is_empty() {
        on.left(
            Rect {
                x: rows.within.x + aside,
                height: rows.rows.at.height,
                ..rows.within
            },
            "No font is called that",
            Ink::of(ground.faint, ground.ground),
        );
    }

    for (row, rect) in rows.seen() {
        let Some(family) = choices.families.get(row) else {
            continue;
        };
        let is_chosen = *family == choices.chosen;
        let is_at = choices.at == Some(row);
        let is_pointed = choices.pointed == Some(row);

        let behind = if is_at {
            ground.lifted
        } else if is_chosen || is_pointed {
            ground.raised
        } else {
            ground.ground
        };

        if is_at || is_chosen {
            on.fill(rect, behind, radius);
        } else {
            on.glow(
                ("family", rows.place, family),
                rect,
                ground.raised,
                radius,
                is_pointed,
            );
        }

        if is_chosen {
            on.icon_within(
                Rect {
                    x: rect.right() - aside - check,
                    width: check,
                    ..rect
                },
                14.0,
                Icon::Check,
                ground.accent_ink,
                behind,
            );
        }

        on.shapes.push(Shape::Named {
            rect: Rect {
                x: rect.x + aside,
                width: (rect.width - 3.0 * aside - check).max(0.0),
                ..rect
            },
            family: family.as_str().into(),
            tint: Tint::solid(ground.text),
            behind,
        });
    }

    on.clip_to(outer);
}

pub fn draw_the_card(whole: Rect, on: &mut Sketch<'_>) {
    on.enter(Entrance::List, (0.0, -6.0));
    on.card(whole, on.wear.ground, on.of(11.0));
}
