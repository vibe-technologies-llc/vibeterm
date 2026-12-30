use std::{collections::HashMap, ops::Range, sync::Arc};

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
use vibeterm_core::Rgb;
use vibeterm_font::{
    Fonts, Hinting, Lettering, Line, Manner, Metrics, Prose, Sign as Letterform, Typeface,
};
use vibeterm_ui::{
    CARD_RADIUS, Icon, Lettered, Letters, Measure, Rect, Ruler, Shape, Size, Tint, Wear, Word,
    columns,
};
use vibeterm_vk::{Adapter, Batch, Clip, Look, Paint, Painted, Painter, PictureId, Quad, Sheet};
use vibeterm_vt::{Attributes, Colours, CursorSeen, CursorShape, Shown, Span, View};

use crate::{
    Result,
    atlas::{Atlas, Slot},
    glyphs::{Glyphs, Room, Setting},
    inked::{inked, screen_ground},
    marks::{Annotation, Marks},
    rows::{MAY_JOIN, Placing, RowQuads, glyph_quad, highlighted, manner_of, packed},
    samples::Samples,
    surround::Surround,
};

const LAYERS: usize = 3;
const STILL: [f32; 2] = [0.0; 2];
const MOST_TRIES: usize = 3;
const MOST_REDRAWS: usize = 3;
const FRAMES_UNSEEN: u64 = 600;
const MOST_PICTURES: usize = 512;
const MOST_PICTURE_BYTES: usize = 512 << 20;
const INTERFACE: [(Size, f32); 4] = [
    (Size::Small, 12.0),
    (Size::Plain, 13.0),
    (Size::Large, 20.0),
    (Size::Code, 12.0),
];
const PARTS_OF_A_PIXEL: f32 = 4.0;
const TOO_ALIKE: f32 = 1.35;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorLook {
    Solid,
    Hollow,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CursorPath {
    pub head: (f32, f32),
    pub tail: (f32, f32),
}

#[derive(Clone, Debug)]
pub struct Hand {
    pub typeface: Typeface,
    pub interface: Arc<Prose>,
    pub lettering: Lettering,
    pub joins: bool,
    pub scale: f32,
}

#[derive(Debug)]
pub struct Screen<'a> {
    pub view: &'a View,
    pub on: Rect,
    pub within: Rect,
    pub shown: Rect,
    pub moved: (f32, f32),
    pub veil: f32,
    pub dim: f32,
    pub lit: f32,
    pub together: f32,
    pub is_over: bool,
    pub cursor: CursorLook,
    pub cursor_path: Option<CursorPath>,
    pub marks: Option<Marks>,
    pub composing: &'a str,
}

impl Screen<'_> {
    fn clip(&self, rect: Rect) -> Rect {
        rect.shared_with(&self.within)
            .moved(self.moved.0, self.moved.1)
            .shared_with(&self.shown)
    }

    fn rounding(&self, scale: f32) -> f32 {
        let Rect { width, height, .. } = self.shown;

        (CARD_RADIUS * scale).round().min(width.min(height) / 2.0)
    }

    fn is_at_rest(&self) -> bool {
        self.moved == (0.0, 0.0)
            && self.shown.shared_with(&self.within) == self.within
            && !self.is_over
    }
}

#[derive(Debug)]
pub struct Scene<'a> {
    pub size: (u32, u32),
    pub window: Rect,
    pub radius: f32,
    pub shadow: f32,
    pub opacity: f32,
    pub carded: f32,
    pub wear: &'a Wear,
    pub selection: Rgb,
    pub screens: &'a [Screen<'a>],
    pub shapes: &'a [Shape],
}

impl Hand {
    fn of_the_interface(&self, pixels: f32) -> Lettering {
        Lettering {
            hinting: self.lettering.hinting,
            ..Lettering::of(pixels * self.scale)
        }
    }

    fn glyphs(&self, fonts: &Arc<Fonts>) -> (Glyphs, [Glyphs; INTERFACE.len()]) {
        let glyphs = |typeface: &Typeface, lettering, joins| {
            Glyphs::new(Arc::clone(fonts), typeface.clone(), lettering, joins)
        };

        (
            glyphs(&self.typeface, self.lettering, self.joins),
            INTERFACE.map(|(size, pixels)| {
                glyphs(self.typeface_of(size), self.of_the_interface(pixels), false)
            }),
        )
    }

    fn parts_of_a_pixel(&self) -> f32 {
        if matches!(self.lettering.hinting, Hinting::None | Hinting::Slight) {
            PARTS_OF_A_PIXEL
        } else {
            1.0
        }
    }

    fn typeface_of(&self, size: Size) -> &Typeface {
        if size.is_of_the_terminal() {
            &self.typeface
        } else {
            self.interface.typeface()
        }
    }
}

#[derive(Debug)]
struct Ruling {
    prose: Arc<Prose>,
    scale: f32,
}

impl Ruler for Ruling {
    fn width_of(&self, text: &str, size: Size, is_bold: bool) -> f32 {
        let pixels = pixels_of(size) * self.scale;

        self.prose
            .line(text, pixels, Manner::of(is_bold, false))
            .width
    }
}

struct Held {
    id: PictureId,
    bytes: usize,
    seen: u64,
}

#[derive(Clone, Copy, Debug)]
struct Written {
    size: Size,
    tint: Tint,
    behind: Rgb,
    is_bold: bool,
}

impl Written {
    fn quad(&self, slot: &Slot, x: f32, y: f32) -> Quad {
        glyph_quad(
            slot,
            x,
            y,
            self.tint.colour,
            self.behind,
            opacity_of(self.tint),
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Laid {
    view: u64,
    first: usize,
    first_row: usize,
    rows: usize,
    columns: usize,
    at: (f32, f32),
}

impl Laid {
    fn of(screen: &Screen<'_>, before: Option<&Self>) -> Self {
        Self {
            view: screen.view.id,
            first: before.map_or(0, Self::after),
            first_row: before.map_or(0, |before| before.first_row + before.rows),
            rows: screen.view.rows.len(),
            columns: usize::from(screen.view.size.columns.get()),
            at: (screen.on.x, screen.on.y - screen.view.shift as f32),
        }
    }

    fn after(&self) -> usize {
        self.first + LAYERS * self.cells()
    }

    fn cells(&self) -> usize {
        self.rows * self.columns
    }

    fn what_is_filled(&self, rows: &[[usize; LAYERS]], layer: usize) -> Option<Range<u32>> {
        let first = rows.iter().position(|filled| filled[layer] > 0)?;
        let last = rows.iter().rposition(|filled| filled[layer] > 0)?;
        let start = self.first + layer * self.cells();

        let from = start + first * self.columns;
        let to = start + last * self.columns + rows[last][layer];

        Some(from as u32..to as u32)
    }
}

pub struct Renderer {
    painter: Painter,
    atlas: Atlas,
    cells: Glyphs,
    interface: [Glyphs; INTERFACE.len()],
    samples: Samples,
    typeface: Typeface,
    prose: Arc<Prose>,
    parts: f32,
    scale: f32,
    laid: Vec<Laid>,
    filled: Vec<[usize; LAYERS]>,
    is_all_stale: bool,
    row: RowQuads,
    loose: Vec<Quad>,
    batches: Vec<Batch>,
    pictures: HashMap<u64, Held>,
    frame: u64,
    unsettled_in_a_row: usize,
}

impl Renderer {
    pub fn new(painter: Painter, fonts: &Arc<Fonts>, hand: &Hand) -> Self {
        let (cells, interface) = hand.glyphs(fonts);

        Self {
            painter,
            atlas: Atlas::default(),
            cells,
            interface,
            samples: Samples::new(fonts, hand.lettering.hinting, hand.scale),
            typeface: hand.typeface.clone(),
            prose: Arc::clone(&hand.interface),
            parts: hand.parts_of_a_pixel(),
            scale: hand.scale,
            laid: Vec::new(),
            filled: Vec::new(),
            is_all_stale: true,
            row: RowQuads::default(),
            loose: Vec::new(),
            batches: Vec::new(),
            pictures: HashMap::new(),
            frame: 0,
            unsettled_in_a_row: 0,
        }
    }

    pub fn adapter(&self) -> Adapter {
        self.painter.adapter()
    }

    pub fn painter(&mut self) -> &mut Painter {
        &mut self.painter
    }

    pub fn metrics(&self) -> Metrics {
        self.cells.metrics()
    }

    pub fn write_with(&mut self, fonts: &Arc<Fonts>, hand: &Hand) {
        (self.cells, self.interface) = hand.glyphs(fonts);
        self.samples = Samples::new(fonts, hand.lettering.hinting, hand.scale);
        self.typeface = hand.typeface.clone();
        self.atlas = Atlas::default();
        self.prose = Arc::clone(&hand.interface);
        self.parts = hand.parts_of_a_pixel();
        self.scale = hand.scale;
        self.is_all_stale = true;
    }

    pub fn wants_another_frame(&self) -> bool {
        (1..=MOST_REDRAWS).contains(&self.unsettled_in_a_row)
    }

    pub fn draw_all_again(&mut self) {
        self.is_all_stale = true;
    }

    pub fn drop_unseen_pictures(&mut self) -> Result<()> {
        self.drop_pictures_older_than(self.frame)
    }

    pub fn paint(&mut self, scene: &Scene<'_>) -> Result<Painted> {
        let painted = self.paint_once(scene);

        if painted.is_err() {
            self.is_all_stale = true;
        }

        painted
    }

    fn paint_once(&mut self, scene: &Scene<'_>) -> Result<Painted> {
        if self.painter.size() != scene.size {
            self.painter.resize(scene.size)?;
        }

        self.painter.wait()?;
        self.frame += 1;

        let mut is_settled = false;

        for attempt in 1..=MOST_TRIES {
            if let Err(error) = self.compose(scene) {
                self.clear_dropped_pages();
                return Err(error);
            }

            if !self.atlas.has_dropped() {
                is_settled = true;
                break;
            }

            if attempt == MOST_TRIES {
                self.blank_what_was_dropped()?;
            }

            self.clear_dropped_pages();
        }

        let look = Look {
            screen: [scene.size.0 as f32, scene.size.1 as f32],
            window_at: [scene.window.x, scene.window.y],
            window_size: [scene.window.width, scene.window.height],
            radius: scene.radius,
            cell_width: self.metrics().cell.width.get() as f32,
            moved: [0.0; 2],
        };
        let painted = self.painter.paint(&look, &self.batches)?;

        self.is_all_stale = !is_settled;
        self.unsettled_in_a_row = if is_settled {
            0
        } else {
            self.unsettled_in_a_row.saturating_add(1)
        };
        self.samples.end_a_frame();
        self.drop_pictures_unseen()?;

        Ok(painted)
    }

    fn blank_what_was_dropped(&mut self) -> Result<()> {
        let count = self.first_loose() + self.loose.len();
        let dropped = self.atlas.dropped();
        let quads = self.painter.quads(count)?;

        for quad in &mut quads[..count] {
            if is_from_any(quad, dropped) {
                *quad = Quad::NOTHING;
            }
        }

        Ok(())
    }

    fn clear_dropped_pages(&mut self) {
        if !self.atlas.has_dropped() {
            return;
        }

        for (sheet, page) in self.atlas.take_dropped() {
            self.atlas.empty(sheet, page, &mut self.painter);
            self.cells.forget_page(sheet, page);

            for glyphs in &mut self.interface {
                glyphs.forget_page(sheet, page);
            }

            self.samples.forget_page(sheet, page);
        }

        self.is_all_stale = true;
    }

    fn compose(&mut self, scene: &Scene<'_>) -> Result<()> {
        self.atlas.begin_a_frame();
        self.loose.clear();
        self.batches.clear();

        self.lay_out(scene.screens);
        self.see_the_pictures(scene.screens);
        self.draw_ground(scene);
        self.set_all_rows(scene)?;

        for (place, screen) in scene.screens.iter().enumerate() {
            self.draw_screen(self.laid[place], screen, scene)?;
        }

        self.draw_shapes(scene.shapes, (scene.window.x, scene.window.y));

        let first = self.first_loose();
        let count = first + self.loose.len();
        let had_room = self.painter.room_for_quads() >= count;
        let quads = self.painter.quads(count)?;

        quads[first..count].copy_from_slice(&self.loose);

        if !had_room {
            self.is_all_stale = true;
            self.set_all_rows(scene)?;
        }

        Ok(())
    }

    fn lay_out(&mut self, screens: &[Screen<'_>]) {
        let is_as_before = self.laid.len() == screens.len()
            && screens.iter().enumerate().all(|(place, screen)| {
                let beside = place.checked_sub(1).map(|beside| &self.laid[beside]);

                Laid::of(screen, beside) == self.laid[place]
            });

        if is_as_before {
            return;
        }

        self.is_all_stale = true;
        self.laid.clear();

        for screen in screens {
            self.laid.push(Laid::of(screen, self.laid.last()));
        }
    }

    fn see_the_pictures(&mut self, screens: &[Screen<'_>]) {
        for shown in screens.iter().flat_map(|screen| &screen.view.pictures) {
            if let Some(held) = self.pictures.get_mut(&shown.serial) {
                held.seen = self.frame;
            }
        }
    }

    fn first_loose(&self) -> usize {
        self.laid.last().map_or(0, Laid::after)
    }

    fn set_all_rows(&mut self, scene: &Scene<'_>) -> Result<()> {
        let rows = self.laid.iter().map(|laid| laid.rows).sum();

        self.filled.resize(rows, [0; LAYERS]);

        for (place, screen) in scene.screens.iter().enumerate() {
            self.set_rows(self.laid[place], screen, scene)?;
        }

        Ok(())
    }

    fn draw_ground(&mut self, scene: &Scene<'_>) {
        let start = self.loose.len();
        let scale = scene.carded * self.scale;

        if scene.shadow > 0.0 {
            let around = scene.window.inset(-scene.shadow);

            self.loose.push(Quad {
                at: [around.x, around.y + scene.shadow * 0.2],
                size: [around.width, around.height],
                from: [0.0, scene.radius, 0.0, 0.0],
                colour: [0, 0, 0, 110],
                paint: Paint::Shadow,
                extra: scene.shadow,
                ..Quad::default()
            });
        }

        let whole = match scene.screens {
            _ if scene.carded > 0.0 => scene.wear.floor,
            [screen] => screen_ground(screen.view),
            _ => scene.wear.ground,
        };
        let alpha = (scene.opacity * 255.0).round() as u8;
        let others: Vec<(Rect, Rgb, f32)> = scene
            .screens
            .iter()
            .filter(|screen| !screen.is_over)
            .map(|screen| {
                (
                    screen.shown,
                    screen_ground(screen.view),
                    screen.rounding(scale),
                )
            })
            .filter(|(_, ground, _)| *ground != whole)
            .collect();

        let holes = if alpha < u8::MAX {
            others.as_slice()
        } else {
            &[]
        };

        let floor = without(scene.window, holes.iter().map(|(rect, ..)| *rect))
            .into_iter()
            .map(|rect| (rect, whole, 0.0));

        for (rect, ground, radius) in floor.chain(others.iter().copied()) {
            self.loose.push(Quad {
                at: [rect.x, rect.y],
                size: [rect.width, rect.height],
                colour: packed(ground, alpha),
                extra: radius,
                ..Quad::default()
            });
        }

        self.batch(start, None, None, STILL);

        for (rect, _, radius) in holes {
            self.draw_floor_in_the_corners(*rect, *radius, packed(whole, alpha));
        }
    }

    fn draw_floor_in_the_corners(&mut self, card: Rect, radius: f32, colour: [u8; 4]) {
        if radius <= 0.0 {
            return;
        }

        let around = card.inset(-radius);

        for (x, y) in [
            (card.x, card.y),
            (card.right() - radius, card.y),
            (card.x, card.bottom() - radius),
            (card.right() - radius, card.bottom() - radius),
        ] {
            let start = self.loose.len();

            self.loose.push(Quad {
                at: [around.x, around.y],
                size: [around.width, around.height],
                from: [radius, 0.0, 0.0, 0.0],
                colour,
                paint: Paint::Border,
                extra: 2.0 * radius,
                ..Quad::default()
            });
            self.batch(
                start,
                None,
                Some(clip_of(Rect::new(x, y, radius, radius))),
                STILL,
            );
        }
    }

    fn set_rows(&mut self, laid: Laid, screen: &Screen<'_>, scene: &Scene<'_>) -> Result<()> {
        let metrics = self.metrics();
        let height = metrics.cell.height.get() as f32;
        let columns = laid.columns;
        let cells = laid.cells();
        let is_all = self.is_all_stale;
        let count = self.first_loose();

        self.painter.quads(count)?;

        for (row, seen) in screen.view.rows.iter().enumerate() {
            if !is_all && !seen.has_changed {
                continue;
            }

            let at = Placing {
                x: screen.on.x,
                y: laid.at.1 + row as f32 * height,
                metrics,
                wear: scene.wear,
                selection: scene.selection,
            };
            let mut with = Setting {
                atlas: &mut self.atlas,
                painter: &mut self.painter,
            };

            self.row
                .set(seen, screen.view, &at, &mut self.cells, &mut with);

            let quads = self.painter.quads(count)?;
            let filled = &mut self.filled[laid.first_row + row];

            for (layer, set) in [&self.row.backs, &self.row.glyphs, &self.row.lines]
                .into_iter()
                .enumerate()
            {
                let start = laid.first + layer * cells + row * columns;
                let place = &mut quads[start..start + columns];
                let taken = set.len().min(columns);

                let stale = if is_all { columns } else { filled[layer] };

                place[..taken].copy_from_slice(&set[..taken]);
                place[taken..stale.max(taken)].fill(Quad::NOTHING);
                filled[layer] = taken;
            }
        }

        Ok(())
    }

    fn draw_screen(&mut self, laid: Laid, screen: &Screen<'_>, scene: &Scene<'_>) -> Result<()> {
        let cell = self.metrics().cell;
        let clip = clip_of(screen.clip(Rect {
            width: laid.columns as f32 * cell.width.get() as f32,
            height: f32::from(screen.view.size.rows.get()) * cell.height.get() as f32,
            ..screen.on
        }));
        let is_clipped = screen.view.shift > 0 || scene.screens.len() > 1 || !screen.is_at_rest();
        let moved = [screen.moved.0, screen.moved.1];

        if screen.is_over || scene.carded > 0.0 && scene.opacity >= 1.0 {
            self.cover(screen, scene, 1.0);
        }

        self.draw_around_the_cells(laid, screen, scene);

        let between_lines = is_clipped.then_some(clip);
        let filled = &self.filled[laid.first_row..][..laid.rows];

        let [backs, glyphs, lines] = [0, 1, 2].map(|layer| {
            laid.what_is_filled(filled, layer).map(|quads| Batch {
                quads,
                picture: None,
                clip: between_lines,
                moved,
            })
        });
        let above = screen
            .view
            .pictures
            .partition_point(|shown| shown.depth < 0);

        self.batches.extend(backs);

        for shown in &screen.view.pictures[..above] {
            self.draw_picture(laid, shown, screen, clip)?;
        }

        self.batches.extend(glyphs);
        self.batches.extend(lines);

        for shown in &screen.view.pictures[above..] {
            self.draw_picture(laid, shown, screen, clip)?;
        }

        if let Some(marks) = &screen.marks {
            self.draw_marks(laid, marks, screen, scene);
        }

        let start = self.loose.len();

        if let Some(cursor) = &screen.view.cursor {
            if screen.composing.is_empty() {
                self.draw_cursor(laid, cursor, screen, scene);
            } else {
                self.draw_composing(laid, cursor, screen, scene);
            }
        }

        self.batch(start, None, between_lines, moved);

        if screen.dim > 0.0 {
            self.cover(screen, scene, screen.dim);
        }

        if screen.veil > 0.0 && scene.opacity >= 1.0 {
            self.cover(screen, scene, screen.veil);
        }

        if scene.carded > 0.0 {
            self.draw_edge(screen, scene);
        }

        Ok(())
    }

    fn draw_around_the_cells(&mut self, laid: Laid, screen: &Screen<'_>, scene: &Scene<'_>) {
        let Some(surround) = Surround::of(screen.view) else {
            return;
        };

        let cell = self.metrics().cell;
        let width = cell.width.get() as f32;
        let height = cell.height.get() as f32;
        let radius = screen.rounding(scene.carded * self.scale);
        let moved = [screen.moved.0, screen.moved.1];

        let Rect { x, y, .. } = screen.on;
        let whole = screen.within;
        let ground = screen_ground(screen.view);
        let of_its_own = |colour: &Rgb| *colour != ground;
        let left_side = surround.left().filter(of_its_own);
        let right_side = surround.right().filter(of_its_own);
        let right = x + laid.columns as f32 * width;
        let bottom = y + f32::from(screen.view.size.rows.get()) * height;

        let above = (y - whole.y).max(0.0);
        let below = (whole.bottom() - bottom).max(0.0);
        let before = (x - whole.x).max(0.0);
        let after = (whole.right() - right).max(0.0);

        let start = self.loose.len();
        let mut fill = |rect: Rect, colour: Rgb| {
            self.loose.push(Quad {
                at: [rect.x, rect.y],
                size: [rect.width, rect.height],
                colour: packed(colour, u8::MAX),
                ..Quad::default()
            });
        };

        for (first, count, colour) in surround.runs().filter(|run| of_its_own(&run.2)) {
            let left = x + first as f32 * width;
            let wide = count as f32 * width;

            fill(Rect::new(left, whole.y, wide, above), colour);
            fill(Rect::new(left, bottom, wide, below), colour);
        }

        for (column, wide, colour) in [(whole.x, before, left_side), (right, after, right_side)] {
            if let Some(colour) = colour {
                fill(Rect::new(column, y, wide, bottom - y), colour);
            }
        }

        self.batch(start, None, Some(clip_of(screen.clip(whole))), moved);

        let corners = [
            (Rect::new(whole.x, whole.y, before, above), left_side),
            (Rect::new(right, whole.y, after, above), right_side),
            (Rect::new(whole.x, bottom, before, below), left_side),
            (Rect::new(right, bottom, after, below), right_side),
        ];

        for (corner, colour) in corners {
            let Some(colour) = colour else {
                continue;
            };
            let start = self.loose.len();

            self.loose.push(boxed(whole, Tint::solid(colour), radius));
            self.batch(start, None, Some(clip_of(screen.clip(corner))), moved);
        }
    }

    fn draw_edge(&mut self, screen: &Screen<'_>, scene: &Scene<'_>) {
        const LIT: f32 = 2.0;

        let start = self.loose.len();
        let radius = screen.rounding(scene.carded * self.scale);
        let shown = scene.carded * (1.0 - screen.veil);
        let plain = (1.0 - screen.lit).min(1.0 - screen.together).max(0.0);
        let focused = (screen.lit * (1.0 - screen.together)).max(0.0);

        let edges = [
            (scene.wear.line, 1.0, plain),
            (scene.wear.accent, LIT, focused),
            (scene.wear.together, LIT, screen.together),
        ];

        self.loose.extend(
            edges
                .into_iter()
                .filter(|(_, _, opacity)| *opacity > 0.0)
                .map(|(colour, width, opacity)| Quad {
                    from: [(width * self.scale).round().max(1.0), 0.0, 0.0, 0.0],
                    paint: Paint::Border,
                    ..boxed(
                        screen.shown,
                        Tint::solid(colour).faded(shown * opacity),
                        radius,
                    )
                }),
        );
        self.batch(start, None, None, STILL);
    }

    fn cover(&mut self, screen: &Screen<'_>, scene: &Scene<'_>, opacity: f32) {
        let start = self.loose.len();
        let radius = screen.rounding(scene.carded * self.scale);
        let Rect {
            x,
            y,
            width,
            height,
        } = screen.shown;

        self.loose.push(Quad {
            at: [x, y],
            size: [width, height],
            colour: packed(
                screen_ground(screen.view),
                (opacity * scene.opacity * 255.0).round() as u8,
            ),
            extra: radius,
            ..Quad::default()
        });
        self.batch(start, None, None, STILL);
    }

    fn draw_marks(&mut self, laid: Laid, marks: &Marks, screen: &Screen<'_>, scene: &Scene<'_>) {
        let start = self.loose.len();
        let cell = self.metrics().cell;
        let height = cell.height.get() as f32;
        let width = cell.width.get() as f32;
        let right = screen.on.x + laid.columns as f32 * width;
        let behind = screen_ground(screen.view);

        for (row, seen) in screen.view.rows.iter().enumerate() {
            let y = laid.at.1 + row as f32 * height;
            let beside = Rect::new(screen.on.x - marks.margin, y, marks.margin, height);

            self.loose
                .extend(marks.sign_of(seen, beside, self.scale, scene.wear));

            let Some(Annotation { text, colour }) = marks.annotation_of(seen, scene.wear) else {
                continue;
            };
            let letters = letters_of(self.interface[place_of(Size::Code)].metrics());

            let left = right - text.chars().count() as f32 * letters.width;
            let used = screen.on.x + (seen.row.used() + 2) as f32 * width;

            if left > used {
                self.draw_text(
                    (left, letters.top_within(y, height)),
                    &text,
                    &Written {
                        size: Size::Code,
                        tint: Tint::solid(colour),
                        behind,
                        is_bold: false,
                    },
                );
            }
        }

        let rows = f32::from(screen.view.size.rows.get());
        let clip = clip_of(screen.clip(Rect::new(
            screen.on.x - marks.margin,
            screen.on.y,
            right - screen.on.x + marks.margin,
            rows * height,
        )));

        self.batch(start, None, Some(clip), [screen.moved.0, screen.moved.1]);
    }

    fn draw_picture(
        &mut self,
        laid: Laid,
        shown: &Shown,
        screen: &Screen<'_>,
        clip: Clip,
    ) -> Result<()> {
        let size = shown.picture.size();
        let frame = self.frame;

        if !self.pictures.contains_key(&shown.serial) {
            if self.pictures.len() == MOST_PICTURES {
                self.drop_pictures_older_than(frame)?;
            }

            if self.pictures.len() == MOST_PICTURES {
                return Ok(());
            }

            let rgba = shown.picture.rgba();

            let added = match self.painter.add_picture((size.width, size.height), rgba) {
                Err(error) if error.is_for_want_of_memory() => None,
                added => added?,
            };

            if let Some(id) = added {
                self.pictures.insert(
                    shown.serial,
                    Held {
                        id,
                        bytes: rgba.len(),
                        seen: frame,
                    },
                );
            }
        }

        let Some(held) = self.pictures.get(&shown.serial) else {
            return Ok(());
        };

        let id = held.id;
        let start = self.loose.len();
        let width = size.width as f32;
        let height = size.height as f32;

        self.loose.push(Quad {
            at: [screen.on.x + shown.on.x, laid.at.1 + shown.on.y],
            size: [shown.on.width, shown.on.height],
            from: [
                shown.source.x / width,
                shown.source.y / height,
                shown.source.width / width,
                shown.source.height / height,
            ],
            colour: [255; 4],
            paint: Paint::Picture,
            ..Quad::default()
        });
        self.batch(
            start,
            Some(id),
            Some(clip),
            [screen.moved.0, screen.moved.1],
        );
        Ok(())
    }

    fn drop_pictures_unseen(&mut self) -> Result<()> {
        let held: usize = self.pictures.values().map(|held| held.bytes).sum();
        let is_over = held > MOST_PICTURE_BYTES || self.pictures.len() == MOST_PICTURES;
        let oldest = self
            .frame
            .saturating_sub(if is_over { 1 } else { FRAMES_UNSEEN });

        self.drop_pictures_older_than(oldest)
    }

    fn drop_pictures_older_than(&mut self, oldest: u64) -> Result<()> {
        let unseen: Vec<u64> = self
            .pictures
            .iter()
            .filter(|(_, held)| held.seen < oldest)
            .map(|(serial, _)| *serial)
            .collect();

        for serial in unseen {
            if let Some(held) = self.pictures.remove(&serial) {
                self.painter.drop_picture(held.id)?;
            }
        }

        Ok(())
    }

    fn draw_cursor(
        &mut self,
        laid: Laid,
        cursor: &CursorSeen,
        screen: &Screen<'_>,
        scene: &Scene<'_>,
    ) {
        let metrics = self.metrics();
        let view = screen.view;
        let width = metrics.cell.width.get() as f32;
        let height = metrics.cell.height.get() as f32;
        let x = screen.on.x + f32::from(cursor.at.column) * width;
        let y = laid.at.1 + f32::from(cursor.at.row) * height;
        let cells = if cursor.is_wide { 2 } else { 1 };

        let wide = width * f32::from(cells as u8);
        let line = (metrics.line as f32).max(self.scale.round());

        let Some(seen) = view.rows.get(usize::from(cursor.at.row)) else {
            return;
        };
        let Some(cell) = seen.row.cells().get(usize::from(cursor.at.column)) else {
            return;
        };

        let at = Placing {
            x,
            y,
            metrics,
            wear: scene.wear,
            selection: scene.selection,
        };
        let (ink, _) = highlighted(
            inked(cell, &view.colours, view.is_inverse),
            cursor.at.column,
            &seen.highlights,
            &at,
        );
        let Colours {
            cursor: own,
            foreground,
            background,
            ..
        } = view.colours;

        let colour = [own, foreground, background]
            .into_iter()
            .find(|colour| vibeterm_ui::contrast(*colour, ink.behind) >= TOO_ALIKE)
            .unwrap_or(ink.letter);
        let fill = |at: [f32; 2], size: [f32; 2]| Quad {
            at,
            size,
            colour: packed(colour, 255),
            ..Quad::default()
        };

        let thick = (2.0 * line).round();
        let shape = match cursor.shape {
            CursorShape::Block => Rect::new(x, y, wide, height),
            CursorShape::Beam => Rect::new(x, y, line.max(2.0 * self.scale).round(), height),
            CursorShape::Underline => Rect::new(x, y + height - thick, wide, thick),
        };

        if let Some(path) = screen
            .cursor_path
            .filter(|_| screen.cursor == CursorLook::Solid)
        {
            self.loose.push(smear(shape, path, packed(colour, 255)));

            if path.head != (0.0, 0.0) {
                return;
            }
        }

        match (screen.cursor, cursor.shape) {
            (CursorLook::Hidden, _) => {}

            (CursorLook::Hollow, _) => self.loose.push(Quad {
                from: [line, 0.0, 0.0, 0.0],
                paint: Paint::Border,
                ..fill([x, y], [wide, height])
            }),

            (CursorLook::Solid, CursorShape::Beam | CursorShape::Underline) => {
                self.loose
                    .push(fill([shape.x, shape.y], [shape.width, shape.height]));
            }

            (CursorLook::Solid, CursorShape::Block) => {
                self.loose.push(fill([x, y], [wide, height]));

                if cell.attributes.has(Attributes::HIDDEN)
                    || cell.span == Span::LeftForTheNextRow
                    || cell.letter == vibeterm_vt::PLACEHOLDER
                {
                    return;
                }

                let more = seen.row.more(cursor.at.column);
                let slot = self.cells.cluster(
                    cell.letter,
                    more.map_or("", |more| more.joined.as_str()),
                    manner_of(cell.attributes),
                    Room::of(cells),
                    &mut Setting {
                        atlas: &mut self.atlas,
                        painter: &mut self.painter,
                    },
                );

                if let Some(slot) = slot {
                    self.loose
                        .push(glyph_quad(&slot, x, y, ink.behind, colour, 255));
                }
            }
        }
    }

    fn draw_composing(
        &mut self,
        laid: Laid,
        cursor: &CursorSeen,
        screen: &Screen<'_>,
        scene: &Scene<'_>,
    ) {
        let composing = lay_out_composing(
            screen.composing,
            usize::from(cursor.at.column),
            laid.columns,
        );

        if composing.taken == 0 {
            return;
        }

        let metrics = self.metrics();
        let width = metrics.cell.width.get() as f32;
        let height = metrics.cell.height.get() as f32;
        let start_x = screen.on.x + composing.start as f32 * width;
        let y = laid.at.1 + f32::from(cursor.at.row) * height;
        let behind = scene.wear.raised;

        self.loose.push(Quad {
            at: [start_x, y],
            size: [composing.taken as f32 * width, height],
            colour: packed(behind, 255),
            ..Quad::default()
        });
        self.loose.push(Quad {
            at: [start_x, y + metrics.underline as f32],
            size: [composing.taken as f32 * width, metrics.line as f32],
            colour: packed(scene.wear.accent, 255),
            ..Quad::default()
        });

        for Composed {
            cluster,
            column,
            cells,
        } in composing.clusters
        {
            let mut letters = cluster.chars();

            let Some(first) = letters.next() else {
                continue;
            };
            let slot = self.cells.cluster(
                first,
                letters.as_str(),
                Manner::Plain,
                Room::of(cells),
                &mut Setting {
                    atlas: &mut self.atlas,
                    painter: &mut self.painter,
                },
            );

            if let Some(slot) = slot {
                let x = screen.on.x + column as f32 * width;

                self.loose
                    .push(glyph_quad(&slot, x, y, scene.wear.text, behind, 255));
            }
        }
    }

    fn draw_shapes(&mut self, shapes: &[Shape], from: (f32, f32)) {
        let mut start = self.loose.len();
        let mut clip = None;

        for shape in shapes {
            match shape {
                Shape::ClipTo(rect) => {
                    self.batch(start, None, clip, STILL);
                    start = self.loose.len();
                    clip = rect.map(|rect| clip_of(rect.moved(from.0, from.1)));
                }

                Shape::Fill { rect, tint, radius } => {
                    self.loose
                        .push(boxed(rect.moved(from.0, from.1), *tint, *radius));
                }

                Shape::Light {
                    rect,
                    tint,
                    radius,
                    middle,
                    reach,
                    gaps,
                } => self.loose.push(Quad {
                    from: [
                        *middle,
                        *reach,
                        gaps.map_or(0.0, |gaps| gaps.shown),
                        gaps.map_or(0.0, |gaps| gaps.step),
                    ],
                    paint: Paint::Light,
                    ..boxed(rect.moved(from.0, from.1), *tint, *radius)
                }),

                Shape::Border {
                    rect,
                    tint,
                    radius,
                    width,
                } => self.loose.push(Quad {
                    from: [*width, 0.0, 0.0, 0.0],
                    paint: Paint::Border,
                    ..boxed(rect.moved(from.0, from.1), *tint, *radius)
                }),

                Shape::Shadow { rect, reach, tint } => {
                    let around = rect.moved(from.0, from.1).inset(-reach);

                    self.loose.push(Quad {
                        from: [1.0, reach / 2.0, 0.0, 0.0],
                        paint: Paint::Shadow,
                        ..boxed(around, *tint, *reach)
                    });
                }

                Shape::Text {
                    x,
                    y,
                    text,
                    size,
                    tint,
                    behind,
                    is_bold,
                } => self.draw_text(
                    (from.0 + x, from.1 + y),
                    text,
                    &Written {
                        size: *size,
                        tint: *tint,
                        behind: *behind,
                        is_bold: *is_bold,
                    },
                ),

                Shape::Named {
                    rect,
                    family,
                    tint,
                    behind,
                } => self.draw_a_name(rect.moved(from.0, from.1), family, *tint, *behind),

                Shape::Specimen {
                    rect,
                    words,
                    lettered,
                    behind,
                    opacity,
                } => self.draw_specimen(
                    rect.moved(from.0, from.1),
                    words,
                    lettered,
                    *behind,
                    *opacity,
                ),

                Shape::Moving(_) => {}

                Shape::Icon {
                    rect,
                    icon,
                    tint,
                    behind,
                } => self.draw_icon(rect.moved(from.0, from.1), *icon, *tint, *behind),
            }
        }

        self.batch(start, None, clip, STILL);
    }

    fn draw_text(&mut self, at: (f32, f32), text: &str, written: &Written) {
        let size = written.size;
        let mut with = Setting {
            atlas: &mut self.atlas,
            painter: &mut self.painter,
        };

        if !size.is_of_the_terminal() {
            let manner = Manner::of(written.is_bold, false);
            let line = self.prose.line(text, pixels_of(size) * self.scale, manner);
            let glyphs = &mut self.interface[place_of(size)];

            write_prose(
                &line,
                at,
                self.parts,
                written,
                glyphs,
                &mut with,
                &mut self.loose,
            );
            return;
        }

        let glyphs = match INTERFACE.iter().position(|(of, _)| *of == size) {
            Some(place) => &mut self.interface[place],
            None => &mut self.cells,
        };

        write_in_cells(text, at, written, glyphs, &mut with, &mut self.loose);
    }

    fn draw_a_name(&mut self, rect: Rect, family: &Arc<str>, tint: Tint, behind: Rgb) {
        let written = Written {
            size: Size::Plain,
            tint,
            behind,
            is_bold: false,
        };

        let Some(voice) = self.samples.voice_of(family) else {
            let letters = letters_of(self.interface[place_of(written.size)].metrics());

            self.draw_text(
                (rect.x, letters.top_within(rect.y, rect.height)),
                family,
                &written,
            );
            return;
        };

        let line = voice.prose.line(family, voice.pixels, Manner::Plain);
        let top = letters_of(voice.glyphs.metrics()).top_within(rect.y, rect.height);

        write_prose(
            &line,
            (rect.x, top),
            self.parts,
            &written,
            &mut voice.glyphs,
            &mut Setting {
                atlas: &mut self.atlas,
                painter: &mut self.painter,
            },
            &mut self.loose,
        );
    }

    fn draw_specimen(
        &mut self,
        rect: Rect,
        words: &[Word],
        lettered: &Lettered,
        behind: Rgb,
        opacity: f32,
    ) {
        let glyphs = self.samples.specimen_of(lettered, &self.typeface);
        let letters = letters_of(glyphs.metrics());
        let rows = words.iter().map(|word| word.row + 1).max().unwrap_or(0);

        let spare = rect.height - letters.height * rows as f32;
        let top = (rect.y + (spare / 2.0).max(0.0)).round();

        for word in words {
            let at = (
                rect.x + letters.width * word.column as f32,
                top + letters.height * word.row as f32,
            );
            let written = Written {
                size: Size::Terminal,
                tint: Tint::solid(word.colour).faded(opacity),
                behind,
                is_bold: word.is_bold,
            };

            write_in_cells(
                &word.text,
                at,
                &written,
                glyphs,
                &mut Setting {
                    atlas: &mut self.atlas,
                    painter: &mut self.painter,
                },
                &mut self.loose,
            );
        }
    }

    fn draw_icon(&mut self, rect: Rect, icon: Icon, tint: Tint, behind: Rgb) {
        let side = rect.width.min(rect.height).round() as u32;

        if side == 0 {
            return;
        }

        let slot = self.interface[0].icon(
            icon,
            side,
            &mut Setting {
                atlas: &mut self.atlas,
                painter: &mut self.painter,
            },
        );

        if let Some(slot) = slot {
            self.loose.push(glyph_quad(
                &slot,
                rect.x.round(),
                rect.y.round(),
                tint.colour,
                behind,
                opacity_of(tint),
            ));
        }
    }

    fn batch(
        &mut self,
        start: usize,
        picture: Option<PictureId>,
        clip: Option<Clip>,
        moved: [f32; 2],
    ) {
        let first = self.first_loose();
        let quads = (first + start) as u32..(first + self.loose.len()) as u32;

        if !quads.is_empty() {
            self.batches.push(Batch {
                quads,
                picture,
                clip,
                moved,
            });
        }
    }
}

fn without(rect: Rect, holes: impl Iterator<Item = Rect>) -> Vec<Rect> {
    holes.fold(vec![rect], |pieces, hole| {
        pieces
            .into_iter()
            .flat_map(|piece| outside(piece, hole))
            .filter(|part| part.width > 0.0 && part.height > 0.0)
            .collect()
    })
}

fn outside(piece: Rect, hole: Rect) -> [Rect; 4] {
    let empty = Rect::new(piece.x, piece.y, 0.0, 0.0);
    let shared = piece.shared_with(&hole);

    if shared.width <= 0.0 || shared.height <= 0.0 {
        return [piece, empty, empty, empty];
    }

    let above = shared.y - piece.y;
    let below = piece.bottom() - shared.bottom();
    let before = shared.x - piece.x;
    let after = piece.right() - shared.right();

    [
        Rect::new(piece.x, piece.y, piece.width, above),
        Rect::new(piece.x, shared.bottom(), piece.width, below),
        Rect::new(piece.x, shared.y, before, shared.height),
        Rect::new(shared.right(), shared.y, after, shared.height),
    ]
}

fn is_from_any(quad: &Quad, pages: &[(Sheet, u32)]) -> bool {
    let sheet = match quad.paint {
        Paint::Coverage => Sheet::Coverage,
        Paint::Coloured => Sheet::Coloured,
        _ => return false,
    };

    pages.contains(&(sheet, quad.from[2] as u32))
}

fn write_prose(
    line: &Line,
    at: (f32, f32),
    parts: f32,
    written: &Written,
    glyphs: &mut Glyphs,
    with: &mut Setting<'_>,
    onto: &mut Vec<Quad>,
) {
    let manner = Manner::of(written.is_bold, false);
    let left = at.0.round();
    let top = at.1.round();

    for placed in &line.signs {
        let x = ((left + placed.x) * parts).round() / parts;
        let whole = x.floor();

        let slot = match placed.sign {
            Letterform::Ours(glyph) => {
                let part = ((x - whole) * parts) as u8;

                glyphs.sign(glyph, manner, (part, parts), with)
            }

            Letterform::Elsewhere { letter, cells } => glyphs
                .letter(letter, manner, Room::of(cells), with)
                .copied(),
        };

        onto.extend(slot.map(|slot| written.quad(&slot, whole, top - placed.y.round())));
    }
}

fn write_in_cells(
    text: &str,
    at: (f32, f32),
    written: &Written,
    glyphs: &mut Glyphs,
    with: &mut Setting<'_>,
    onto: &mut Vec<Quad>,
) {
    let width = glyphs.metrics().cell.width.get() as f32;
    let manner = Manner::of(written.is_bold, false);
    let y = at.1.round();

    let mut x = at.0.round();
    let mut left = text;

    while let Some(letter) = left.chars().next() {
        let run = if glyphs.joins() { run_of(left) } else { "" };

        if let Some(joined) = Some(run)
            .filter(|run| run.len() > 1)
            .and_then(|run| glyphs.joined(run, manner, with))
        {
            for (place, slot) in joined.iter() {
                let x = x + f32::from(*place) * width;

                onto.extend(slot.map(|slot| written.quad(&slot, x, y)));
            }

            x += run.len() as f32 * width;
            left = &left[run.len()..];
            continue;
        }

        let cells = columns(letter);

        left = &left[letter.len_utf8()..];

        if cells == 0 {
            continue;
        }

        let slot = glyphs.letter(letter, manner, Room::of(cells), with);

        onto.extend(slot.map(|slot| written.quad(slot, x, y)));
        x += cells as f32 * width;
    }
}

fn smear(shape: Rect, path: CursorPath, colour: [u8; 4]) -> Quad {
    let CursorPath { head, tail } = path;

    let left = head.0.min(tail.0);
    let top = head.1.min(tail.1);

    Quad {
        at: [shape.x + left, shape.y + top],
        size: [
            shape.width + (head.0 - tail.0).abs(),
            shape.height + (head.1 - tail.1).abs(),
        ],
        from: [tail.0 - left, tail.1 - top, head.0 - left, head.1 - top],
        colour,
        paint: Paint::Smear,
        ..Quad::default()
    }
}

pub fn interface_measure(hand: &Hand) -> Measure {
    let [small, plain, large, code] = INTERFACE.map(|(size, pixels)| {
        letters_of(metrics_at(
            hand.typeface_of(size),
            hand.of_the_interface(pixels),
        ))
    });

    Measure {
        scale: hand.scale,
        small,
        plain,
        large,
        terminal: letters_of(metrics_at(&hand.typeface, hand.lettering)),
        code,
        ruler: Some(Arc::new(Ruling {
            prose: Arc::clone(&hand.interface),
            scale: hand.scale,
        })),
    }
}

fn place_of(size: Size) -> usize {
    INTERFACE
        .iter()
        .position(|(of, _)| *of == size)
        .unwrap_or(0)
}

fn pixels_of(size: Size) -> f32 {
    INTERFACE[place_of(size)].1
}

fn letters_of(metrics: Metrics) -> Letters {
    Letters {
        width: metrics.cell.width.get() as f32,
        height: metrics.cell.height.get() as f32,
        baseline: metrics.baseline as f32,
        capital: metrics.capital as f32,
    }
}

fn run_of(text: &str) -> &str {
    let end = text
        .bytes()
        .position(|letter| !MAY_JOIN.contains(&letter))
        .unwrap_or(text.len());

    &text[..end]
}

pub fn metrics_at(typeface: &Typeface, lettering: Lettering) -> Metrics {
    vibeterm_font::Typesetter::new(typeface.clone(), lettering).metrics()
}

fn boxed(rect: Rect, tint: Tint, radius: f32) -> Quad {
    Quad {
        at: [rect.x, rect.y],
        size: [rect.width, rect.height],
        colour: packed(tint.colour, opacity_of(tint)),
        extra: radius,
        ..Quad::default()
    }
}

fn opacity_of(tint: Tint) -> u8 {
    (tint.opacity.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn clip_of(rect: Rect) -> Clip {
    Clip {
        x: rect.x.floor() as i32,
        y: rect.y.floor() as i32,
        width: rect.width.ceil() as u32,
        height: rect.height.ceil() as u32,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Composed<'a> {
    cluster: &'a str,
    column: usize,
    cells: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Composing<'a> {
    start: usize,
    taken: usize,
    clusters: Vec<Composed<'a>>,
}

fn lay_out_composing(text: &str, cursor: usize, columns: usize) -> Composing<'_> {
    let items: Vec<(&str, usize)> = text
        .graphemes(true)
        .filter_map(|cluster| {
            let cells = cluster.width().min(2);

            (cells > 0).then_some((cluster, cells))
        })
        .collect();
    let total: usize = items.iter().map(|(_, cells)| *cells).sum();
    let start = cursor.min(columns.saturating_sub(total));

    let mut column = start;
    let mut clusters = Vec::with_capacity(items.len());

    for (cluster, cells) in items {
        if column + cells > columns {
            break;
        }

        clusters.push(Composed {
            cluster,
            column,
            cells,
        });
        column += cells;
    }

    Composing {
        start,
        taken: column - start,
        clusters,
    }
}

#[cfg(test)]
mod tests {
    use super::{Composed, lay_out_composing};

    #[test]
    fn composed_text_keeps_clusters_whole_and_moves_left_where_it_fits() {
        let laid = lay_out_composing("e\u{0301}👩\u{200d}🚀a", 8, 10);

        assert_eq!(laid.start, 6);
        assert_eq!(laid.taken, 4);
        assert_eq!(
            laid.clusters,
            vec![
                Composed {
                    cluster: "e\u{0301}",
                    column: 6,
                    cells: 1,
                },
                Composed {
                    cluster: "👩\u{200d}🚀",
                    column: 7,
                    cells: 2,
                },
                Composed {
                    cluster: "a",
                    column: 9,
                    cells: 1,
                },
            ]
        );
    }

    #[test]
    fn composed_text_stops_before_a_cluster_that_does_not_fit_whole() {
        let laid = lay_out_composing("あいうx", 3, 5);

        assert_eq!(laid.start, 0);
        assert_eq!(laid.taken, 4);
        assert_eq!(
            laid.clusters,
            vec![
                Composed {
                    cluster: "あ",
                    column: 0,
                    cells: 2,
                },
                Composed {
                    cluster: "い",
                    column: 2,
                    cells: 2,
                },
            ]
        );

        let too_narrow = lay_out_composing("あ", 0, 1);

        assert_eq!(too_narrow.taken, 0);
        assert!(too_narrow.clusters.is_empty());
    }
}
