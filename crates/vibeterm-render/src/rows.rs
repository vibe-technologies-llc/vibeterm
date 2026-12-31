use vibeterm_core::Rgb;
use vibeterm_font::{Manner, Metrics};
use vibeterm_ui::{Wear, contrast, mixed};
use vibeterm_vk::{Paint, Quad, Sheet};
use vibeterm_vt::{
    Attributes, Cell, Colour, Colours, Highlight, Reason, RowSeen, Span, Underline, View,
};

use crate::{
    atlas::Slot,
    glyphs::{Glyphs, Room, Setting},
    inked::{Ink, inked, screen_ground},
};

const NONE: f32 = -1.0;
const OPAQUE: u8 = u8::MAX;
const FOUND_SHARE: f32 = 0.4;
const LEAST_CONTRAST: f32 = 1.6;
pub const MAY_JOIN: &[u8] = b"!#$%&*+-./:;<=>?@\\^_|~()[]{}";

#[derive(Debug, Default)]
pub struct RowQuads {
    pub backs: Vec<Quad>,
    pub glyphs: Vec<Quad>,
    pub lines: Vec<Quad>,
}

#[derive(Clone, Copy, Debug)]
pub struct Placing<'a> {
    pub x: f32,
    pub y: f32,
    pub metrics: Metrics,
    pub wear: &'a Wear,
}

#[derive(Clone, Copy, Debug)]
struct Worn {
    foreground: Colour,
    background: Colour,
    attributes: Attributes,
    ink: Ink,
    manner: Manner,
    has_lines: bool,
    is_hidden: bool,
}

impl Worn {
    fn by(cell: &Cell, view: &View) -> Self {
        let Cell {
            foreground,
            background,
            attributes,
            ..
        } = *cell;

        Self {
            foreground,
            background,
            attributes,
            ink: inked(cell, &view.colours, view.is_inverse),
            manner: manner_of(attributes),
            has_lines: attributes.underline() != Underline::None
                || attributes.has(Attributes::STRUCK)
                || attributes.has(Attributes::OVERLINED),
            is_hidden: attributes.has(Attributes::HIDDEN),
        }
    }

    fn is_the_same_on(&self, cell: &Cell) -> bool {
        self.foreground == cell.foreground
            && self.background == cell.background
            && self.attributes == cell.attributes
    }
}

impl RowQuads {
    pub fn set(
        &mut self,
        seen: &RowSeen,
        view: &View,
        at: &Placing<'_>,
        glyphs: &mut Glyphs,
        with: &mut Setting<'_>,
    ) {
        self.backs.clear();
        self.glyphs.clear();
        self.lines.clear();

        let width = at.metrics.cell.width.get() as f32;
        let height = at.metrics.cell.height.get() as f32;

        let ground = screen_ground(view);
        let joins = glyphs.joins();
        let is_highlighted = !seen.highlights.is_empty();
        let cells = if is_highlighted {
            seen.row.cells()
        } else {
            seen.row.written()
        };

        let mut worn = Worn::by(&Cell::BLANK, view);
        let mut joined_until = 0;
        let mut apart_until = 0;

        for (column, cell) in (0..).zip(cells) {
            if !worn.is_the_same_on(cell) {
                worn = Worn::by(cell, view);
            }

            let (ink, is_pointed) = if is_highlighted {
                highlighted(worn.ink, column, &seen.highlights, &view.colours, at)
            } else {
                (worn.ink, false)
            };
            let x = at.x + f32::from(column) * width;

            if ink.behind != ground {
                self.back(x, at.y, width, height, ink.behind);
            }

            let more = seen.row.more(column);

            if worn.has_lines || is_pointed {
                self.line(
                    cell.attributes,
                    more.map_or(ink.letter, |more| {
                        view.colours.resolved(more.underline, ink.letter)
                    }),
                    is_pointed,
                    x,
                    at,
                );
            }

            let joined = more.map_or("", |more| more.joined.as_str());

            if cell.letter == ' ' && joined.is_empty()
                || cell.letter == vibeterm_vt::PLACEHOLDER
                || matches!(cell.span, Span::SecondHalf | Span::LeftForTheNextRow)
                || worn.is_hidden
                || column < joined_until
            {
                continue;
            }

            let run = Some(column)
                .filter(|column| joins && *column >= apart_until)
                .and_then(|column| run_from(column, ink, seen, view, at));

            if let Some(run) = run {
                let end = column + run.len() as u16;

                if let Some(joined) = glyphs.joined(&run, worn.manner, with) {
                    joined_until = end;

                    for (place, slot) in joined.iter() {
                        if let Some(slot) = slot {
                            let x = x + f32::from(*place) * width;

                            self.glyphs
                                .push(glyph_quad(slot, x, at.y, ink.letter, ink.behind, OPAQUE));
                        }
                    }

                    continue;
                }

                apart_until = end;
            }

            let quad_of = |slot: &Slot| glyph_quad(slot, x, at.y, ink.letter, ink.behind, OPAQUE);

            if joined.is_empty()
                && let Some(known) = glyphs.known_plain(cell.letter, worn.manner, with)
            {
                self.glyphs.extend(known.map(quad_of));
                continue;
            }

            let room = match cell.span {
                Span::Two => Room::TwoCells,
                _ if is_blank(seen, column + 1) => Room::OneCellAndABlankOne,
                _ => Room::OneCell,
            };

            if joined.is_empty() {
                let slot = glyphs.letter(cell.letter, worn.manner, room, with);

                self.glyphs.extend(slot.map(quad_of));
            } else {
                let slot = glyphs.cluster(cell.letter, joined, worn.manner, room, with);

                self.glyphs.extend(slot.as_ref().map(quad_of));
            }
        }
    }

    fn back(&mut self, x: f32, y: f32, width: f32, height: f32, colour: Rgb) {
        let colour = packed(colour, OPAQUE);

        match self.backs.last_mut() {
            Some(last) if last.colour == colour && last.at[0] + last.size[0] == x => {
                last.size[0] += width;
            }

            _ => self.backs.push(Quad {
                at: [x, y],
                size: [width, height],
                colour,
                ..Quad::default()
            }),
        }
    }

    fn line(
        &mut self,
        attributes: Attributes,
        colour: Rgb,
        is_pointed: bool,
        x: f32,
        at: &Placing<'_>,
    ) {
        let Metrics {
            cell,
            underline,
            strike,
            line,
            ..
        } = at.metrics;
        let style = match attributes.underline() {
            Underline::None if is_pointed => Underline::Single,
            style => style,
        };
        let is_struck = attributes.has(Attributes::STRUCK);
        let is_overlined = attributes.has(Attributes::OVERLINED);

        if style == Underline::None && !is_struck && !is_overlined {
            return;
        }

        let width = cell.width.get() as f32;
        let quad = Quad {
            at: [x, at.y],
            size: [width, cell.height.get() as f32],
            from: [
                underline as f32,
                line as f32,
                if is_struck { strike as f32 } else { NONE },
                if is_overlined { 0.0 } else { NONE },
            ],
            colour: packed(colour, OPAQUE),
            behind: [0; 4],
            paint: Paint::Line,
            extra: f32::from(style as u8),
        };

        match self.lines.last_mut() {
            Some(last)
                if last.at[0] + last.size[0] == x
                    && last.from == quad.from
                    && last.colour == quad.colour
                    && last.extra == quad.extra =>
            {
                last.size[0] += width;
            }

            _ => self.lines.push(quad),
        }
    }
}

fn run_from(first: u16, ink: Ink, seen: &RowSeen, view: &View, at: &Placing<'_>) -> Option<String> {
    let cells = seen.row.cells().get(usize::from(first)..)?;
    let manner = manner_of(cells.first()?.attributes);

    let run: String = (first..)
        .zip(cells)
        .take_while(|(column, cell)| {
            u8::try_from(cell.letter).is_ok_and(|letter| MAY_JOIN.contains(&letter))
                && seen
                    .row
                    .more(*column)
                    .is_none_or(|more| more.joined.is_empty())
                && !cell.attributes.has(Attributes::HIDDEN)
                && manner_of(cell.attributes) == manner
                && highlighted(
                    inked(cell, &view.colours, view.is_inverse),
                    *column,
                    &seen.highlights,
                    &view.colours,
                    at,
                )
                .0 == ink
        })
        .map(|(_, cell)| cell.letter)
        .collect();

    (run.len() > 1).then_some(run)
}

fn is_blank(seen: &RowSeen, column: u16) -> bool {
    seen.row
        .cells()
        .get(usize::from(column))
        .is_some_and(|cell| cell.letter == ' ')
        && seen
            .row
            .more(column)
            .is_none_or(|more| more.joined.is_empty())
}

pub fn manner_of(attributes: Attributes) -> Manner {
    Manner::of(
        attributes.has(Attributes::BOLD),
        attributes.has(Attributes::ITALIC),
    )
}

pub fn glyph_quad(slot: &Slot, x: f32, y: f32, colour: Rgb, behind: Rgb, opacity: u8) -> Quad {
    Quad {
        at: [x + slot.left as f32, y + slot.top as f32],
        size: [slot.width as f32, slot.height as f32],
        from: [slot.x as f32, slot.y as f32, slot.page as f32, 0.0],
        colour: packed(colour, opacity),
        behind: packed(behind, OPAQUE),
        paint: match slot.sheet {
            Sheet::Coverage => Paint::Coverage,
            Sheet::Coloured => Paint::Coloured,
        },
        extra: 0.0,
    }
}

pub const fn packed(colour: Rgb, opacity: u8) -> [u8; 4] {
    [colour.red, colour.green, colour.blue, opacity]
}

pub fn highlighted(
    ink: Ink,
    column: u16,
    highlights: &[Highlight],
    colours: &Colours,
    at: &Placing<'_>,
) -> (Ink, bool) {
    let mut ink = ink;
    let mut is_pointed = false;

    for highlight in highlights {
        if !highlight.columns.contains(&column) {
            continue;
        }

        match highlight.reason {
            Reason::Selected => {
                ink.behind = colours.selection_background;

                match colours.selection_foreground {
                    Some(letter) => ink.letter = letter,

                    None if contrast(ink.letter, ink.behind) < LEAST_CONTRAST => {
                        ink.letter = at.wear.text;
                    }

                    None => {}
                }
            }

            Reason::Found => {
                ink.behind = mixed(at.wear.ground, at.wear.accent, FOUND_SHARE);
            }

            Reason::FoundHere => {
                ink = Ink {
                    letter: at.wear.on_accent,
                    behind: at.wear.accent,
                };
            }

            Reason::Pointed => is_pointed = true,
        }
    }

    (ink, is_pointed)
}
