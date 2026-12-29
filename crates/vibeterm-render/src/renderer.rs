use std::{collections::HashMap, sync::Arc};

use vibeterm_core::Rgb;
use vibeterm_font::{Fonts, Manner, Metrics, Typeface};
use vibeterm_ui::{Icon, Measure, Rect, Shape, Tint, Wear, columns};
use vibeterm_vk::{Adapter, Batch, Clip, Look, Paint, Painted, Painter, PictureId, Quad};
use vibeterm_vt::{Attributes, CursorSeen, CursorShape, Shown, Span, View};

use crate::{
    Result,
    atlas::Atlas,
    glyphs::{Glyphs, Room, Setting},
    inked::inked,
    rows::{Placing, RowQuads, glyph_quad, highlighted, manner_of, packed},
};

const LAYERS: usize = 3;
const MOST_TRIES: usize = 3;
const FRAMES_UNSEEN: u64 = 600;
const MOST_PICTURES: usize = 512;
const MOST_PICTURE_BYTES: usize = 512 << 20;
const INTERFACE_PIXELS: f32 = 13.0;
const TOO_ALIKE: f32 = 1.35;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorLook {
    Solid,
    Hollow,
    Hidden,
}

#[derive(Debug)]
pub struct Screen<'a> {
    pub view: &'a View,
    pub on: Rect,
    pub cursor: CursorLook,
    pub composing: &'a str,
}

#[derive(Debug)]
pub struct Scene<'a> {
    pub size: (u32, u32),
    pub window: Rect,
    pub radius: f32,
    pub shadow: f32,
    pub opacity: f32,
    pub wear: &'a Wear,
    pub selection: Rgb,
    pub screen: Option<Screen<'a>>,
    pub shapes: &'a [Shape],
}

struct Held {
    id: PictureId,
    bytes: usize,
    seen: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Laid {
    rows: usize,
    columns: usize,
    at: (f32, f32),
}

impl Laid {
    fn cells(&self) -> usize {
        self.rows * self.columns
    }
}

pub struct Renderer {
    painter: Painter,
    atlas: Atlas,
    cells: Glyphs,
    interface: Glyphs,
    scale: f32,
    laid: Laid,
    is_all_stale: bool,
    row: RowQuads,
    loose: Vec<Quad>,
    batches: Vec<Batch>,
    pictures: HashMap<u64, Held>,
    frame: u64,
}

impl Renderer {
    pub fn new(
        painter: Painter,
        fonts: &Arc<Fonts>,
        typeface: Typeface,
        pixels: f32,
        scale: f32,
    ) -> Self {
        Self {
            painter,
            atlas: Atlas::default(),
            cells: Glyphs::new(Arc::clone(fonts), typeface.clone(), pixels),
            interface: Glyphs::new(Arc::clone(fonts), typeface, INTERFACE_PIXELS * scale),
            scale,
            laid: Laid::default(),
            is_all_stale: true,
            row: RowQuads::default(),
            loose: Vec::new(),
            batches: Vec::new(),
            pictures: HashMap::new(),
            frame: 0,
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

    pub fn write_with(&mut self, fonts: &Arc<Fonts>, typeface: Typeface, pixels: f32, scale: f32) {
        self.cells = Glyphs::new(Arc::clone(fonts), typeface.clone(), pixels);
        self.interface = Glyphs::new(Arc::clone(fonts), typeface, INTERFACE_PIXELS * scale);
        self.atlas = Atlas::default();
        self.scale = scale;
        self.is_all_stale = true;
    }

    pub fn draw_all_again(&mut self) {
        self.is_all_stale = true;
    }

    pub fn paint(&mut self, scene: &Scene<'_>) -> Result<Painted> {
        if self.painter.size() != scene.size {
            self.painter.resize(scene.size)?;
        }

        self.painter.wait()?;
        self.frame += 1;

        for _ in 0..MOST_TRIES {
            self.compose(scene)?;

            if !self.atlas.has_dropped() {
                break;
            }

            for (sheet, page) in self.atlas.take_dropped() {
                self.cells.forget_page(sheet, page);
                self.interface.forget_page(sheet, page);
            }

            self.is_all_stale = true;
        }

        let look = Look {
            screen: [scene.size.0 as f32, scene.size.1 as f32],
            window_at: [scene.window.x, scene.window.y],
            window_size: [scene.window.width, scene.window.height],
            radius: scene.radius,
            cell_width: self.metrics().cell.width.get() as f32,
        };
        let painted = self.painter.paint(&look, &self.batches)?;

        self.is_all_stale = false;
        self.drop_pictures_unseen()?;

        Ok(painted)
    }

    fn compose(&mut self, scene: &Scene<'_>) -> Result<()> {
        self.atlas.begin_a_frame();
        self.loose.clear();
        self.batches.clear();

        let laid = scene
            .screen
            .as_ref()
            .map_or(Laid::default(), |screen| Laid {
                rows: screen.view.rows.len(),
                columns: usize::from(screen.view.size.columns.get()),
                at: (screen.on.x, screen.on.y),
            });

        if laid != self.laid {
            self.laid = laid;
            self.is_all_stale = true;
        }

        self.draw_ground(scene);

        if let Some(screen) = &scene.screen {
            self.set_rows(screen, scene)?;
            self.draw_screen(screen, scene)?;
        }

        self.draw_shapes(scene.shapes, (scene.window.x, scene.window.y));

        let first = LAYERS * self.laid.cells();
        let count = first + self.loose.len();
        let had_room = self.painter.room_for_quads() >= count;
        let quads = self.painter.quads(count)?;

        quads[first..count].copy_from_slice(&self.loose);

        if !had_room && let Some(screen) = &scene.screen {
            self.is_all_stale = true;
            self.set_rows(screen, scene)?;
        }

        Ok(())
    }

    fn draw_ground(&mut self, scene: &Scene<'_>) {
        let start = self.loose.len();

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

        let behind = scene
            .screen
            .as_ref()
            .map_or(scene.wear.ground, |screen| screen_ground(screen.view));

        self.loose.push(Quad {
            at: [scene.window.x, scene.window.y],
            size: [scene.window.width, scene.window.height],
            colour: packed(behind, (scene.opacity * 255.0).round() as u8),
            ..Quad::default()
        });
        self.batch(start, None, None);
    }

    fn set_rows(&mut self, screen: &Screen<'_>, scene: &Scene<'_>) -> Result<()> {
        let metrics = self.metrics();
        let height = metrics.cell.height.get() as f32;
        let columns = self.laid.columns;
        let cells = self.laid.cells();
        let is_all = self.is_all_stale;
        let count = LAYERS * cells;

        self.painter.quads(count)?;

        for (row, seen) in screen.view.rows.iter().enumerate() {
            if !is_all && !seen.has_changed {
                continue;
            }

            let at = Placing {
                x: screen.on.x,
                y: screen.on.y + row as f32 * height,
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

            for (layer, set) in [&self.row.backs, &self.row.glyphs, &self.row.lines]
                .into_iter()
                .enumerate()
            {
                let start = layer * cells + row * columns;
                let place = &mut quads[start..start + columns];
                let taken = set.len().min(columns);

                place[..taken].copy_from_slice(&set[..taken]);
                place[taken..].fill(Quad::NOTHING);
            }
        }

        Ok(())
    }

    fn draw_screen(&mut self, screen: &Screen<'_>, scene: &Scene<'_>) -> Result<()> {
        let cells = self.laid.cells() as u32;
        let layer = |from: u32, to: u32| Batch {
            quads: from * cells..to * cells,
            picture: None,
            clip: None,
        };
        let height = self.metrics().cell.height.get() as f32;
        let clip = clip_of(Rect {
            width: self.laid.columns as f32 * self.metrics().cell.width.get() as f32,
            height: self.laid.rows as f32 * height,
            ..screen.on
        });
        let above = screen
            .view
            .pictures
            .partition_point(|shown| shown.depth < 0);

        self.batches.push(layer(0, 1));

        for shown in &screen.view.pictures[..above] {
            self.draw_picture(shown, screen.on, clip)?;
        }

        self.batches.push(layer(1, 3));

        for shown in &screen.view.pictures[above..] {
            self.draw_picture(shown, screen.on, clip)?;
        }

        let start = self.loose.len();

        if let Some(cursor) = &screen.view.cursor {
            if screen.composing.is_empty() {
                self.draw_cursor(cursor, screen, scene);
            } else {
                self.draw_composing(cursor, screen, scene);
            }
        }

        self.batch(start, None, None);
        Ok(())
    }

    fn draw_picture(&mut self, shown: &Shown, on: Rect, clip: Clip) -> Result<()> {
        let size = shown.picture.size();
        let frame = self.frame;

        if !self.pictures.contains_key(&shown.serial) {
            if self.pictures.len() == MOST_PICTURES {
                return Ok(());
            }

            let rgba = shown.picture.rgba();

            if let Some(id) = self.painter.add_picture((size.width, size.height), rgba)? {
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

        let Some(held) = self.pictures.get_mut(&shown.serial) else {
            return Ok(());
        };

        held.seen = frame;

        let id = held.id;
        let start = self.loose.len();
        let width = size.width as f32;
        let height = size.height as f32;

        self.loose.push(Quad {
            at: [on.x + shown.on.x, on.y + shown.on.y],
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
        self.batch(start, Some(id), Some(clip));
        Ok(())
    }

    fn drop_pictures_unseen(&mut self) -> Result<()> {
        let held: usize = self.pictures.values().map(|held| held.bytes).sum();
        let is_over = held > MOST_PICTURE_BYTES || self.pictures.len() == MOST_PICTURES;
        let oldest = self
            .frame
            .saturating_sub(if is_over { 1 } else { FRAMES_UNSEEN });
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

    fn draw_cursor(&mut self, cursor: &CursorSeen, screen: &Screen<'_>, scene: &Scene<'_>) {
        let metrics = self.metrics();
        let view = screen.view;
        let width = metrics.cell.width.get() as f32;
        let height = metrics.cell.height.get() as f32;
        let x = screen.on.x + f32::from(cursor.at.column) * width;
        let y = screen.on.y + f32::from(cursor.at.row) * height;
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
        let colour = if vibeterm_ui::contrast(view.colours.cursor, ink.behind) < TOO_ALIKE {
            view.colours.foreground
        } else {
            view.colours.cursor
        };
        let fill = |at: [f32; 2], size: [f32; 2]| Quad {
            at,
            size,
            colour: packed(colour, 255),
            ..Quad::default()
        };

        match (screen.cursor, cursor.shape) {
            (CursorLook::Hidden, _) => {}

            (CursorLook::Hollow, _) => self.loose.push(Quad {
                from: [line, 0.0, 0.0, 0.0],
                paint: Paint::Border,
                ..fill([x, y], [wide, height])
            }),

            (CursorLook::Solid, CursorShape::Beam) => {
                self.loose
                    .push(fill([x, y], [line.max(2.0 * self.scale).round(), height]));
            }

            (CursorLook::Solid, CursorShape::Underline) => {
                let thick = (2.0 * line).round();

                self.loose
                    .push(fill([x, y + height - thick], [wide, thick]));
            }

            (CursorLook::Solid, CursorShape::Block) => {
                self.loose.push(fill([x, y], [wide, height]));

                if cell.attributes.has(Attributes::HIDDEN) || cell.span == Span::LeftForTheNextRow {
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

    fn draw_composing(&mut self, cursor: &CursorSeen, screen: &Screen<'_>, scene: &Scene<'_>) {
        let metrics = self.metrics();
        let width = metrics.cell.width.get() as f32;
        let height = metrics.cell.height.get() as f32;
        let taken: usize = screen.composing.chars().map(columns).sum();
        let last = self.laid.columns.saturating_sub(taken);
        let first = usize::from(cursor.at.column).min(last);
        let mut x = screen.on.x + first as f32 * width;
        let y = screen.on.y + f32::from(cursor.at.row) * height;
        let behind = scene.wear.raised;

        self.loose.push(Quad {
            at: [x, y],
            size: [taken as f32 * width, height],
            colour: packed(behind, 255),
            ..Quad::default()
        });
        self.loose.push(Quad {
            at: [x, y + metrics.underline as f32],
            size: [taken as f32 * width, metrics.line as f32],
            colour: packed(scene.wear.accent, 255),
            ..Quad::default()
        });

        for letter in screen.composing.chars() {
            let cells = columns(letter);

            if cells == 0 {
                continue;
            }

            let slot = self.cells.letter(
                letter,
                Manner::Plain,
                Room::of(cells),
                &mut Setting {
                    atlas: &mut self.atlas,
                    painter: &mut self.painter,
                },
            );

            if let Some(slot) = slot {
                self.loose
                    .push(glyph_quad(&slot, x, y, scene.wear.text, behind, 255));
            }

            x += cells as f32 * width;
        }
    }

    fn draw_shapes(&mut self, shapes: &[Shape], from: (f32, f32)) {
        let mut start = self.loose.len();
        let mut clip = None;

        for shape in shapes {
            match shape {
                Shape::ClipTo(rect) => {
                    self.batch(start, None, clip);
                    start = self.loose.len();
                    clip = rect.map(|rect| clip_of(rect.moved(from.0, from.1)));
                }

                Shape::Fill { rect, tint, radius } => {
                    self.loose
                        .push(boxed(rect.moved(from.0, from.1), *tint, *radius));
                }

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
                    tint,
                    behind,
                    is_bold,
                } => self.draw_text(from.0 + x, from.1 + y, text, *tint, *behind, *is_bold),

                Shape::Icon {
                    rect,
                    icon,
                    tint,
                    behind,
                } => self.draw_icon(rect.moved(from.0, from.1), *icon, *tint, *behind),
            }
        }

        self.batch(start, None, clip);
    }

    fn draw_text(&mut self, x: f32, y: f32, text: &str, tint: Tint, behind: Rgb, is_bold: bool) {
        let width = self.interface.metrics().cell.width.get() as f32;
        let mut x = x.round();

        for letter in text.chars() {
            let cells = columns(letter);

            if cells == 0 {
                continue;
            }

            let slot = self.interface.letter(
                letter,
                Manner::of(is_bold, false),
                Room::of(cells),
                &mut Setting {
                    atlas: &mut self.atlas,
                    painter: &mut self.painter,
                },
            );

            if let Some(slot) = slot {
                self.loose.push(glyph_quad(
                    &slot,
                    x,
                    y.round(),
                    tint.colour,
                    behind,
                    opacity_of(tint),
                ));
            }

            x += cells as f32 * width;
        }
    }

    fn draw_icon(&mut self, rect: Rect, icon: Icon, tint: Tint, behind: Rgb) {
        let side = rect.width.min(rect.height).round() as u32;

        if side == 0 {
            return;
        }

        let slot = self.interface.icon(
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

    fn batch(&mut self, start: usize, picture: Option<PictureId>, clip: Option<Clip>) {
        let first = LAYERS * self.laid.cells();
        let quads = (first + start) as u32..(first + self.loose.len()) as u32;

        if !quads.is_empty() {
            self.batches.push(Batch {
                quads,
                picture,
                clip,
            });
        }
    }
}

pub fn interface_measure(typeface: &Typeface, scale: f32) -> Measure {
    let metrics = metrics_at(typeface, INTERFACE_PIXELS * scale);

    Measure {
        scale,
        letter_width: metrics.cell.width.get() as f32,
        letter_height: metrics.cell.height.get() as f32,
    }
}

pub fn metrics_at(typeface: &Typeface, pixels: f32) -> Metrics {
    vibeterm_font::Typesetter::new(typeface.clone(), pixels).metrics()
}

fn screen_ground(view: &View) -> Rgb {
    if view.is_inverse {
        view.colours.foreground
    } else {
        view.colours.background
    }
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
