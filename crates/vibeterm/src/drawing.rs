use std::{
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

use vibeterm_font::Fonts;
use vibeterm_render::{CursorLook, CursorPath, Renderer, Scene, Screen};
use vibeterm_ui::{Design, Meter, Mover, Position, Shape, Sketch, TabId};
use vibeterm_vk::{Instance, Painted, Painter, Wanted};
use vibeterm_vt::View;
use vibeterm_wayland::Canvas;

use crate::{
    error::Result,
    motion::CursorGlide,
    news::{Herald, News},
    stage::{Frame, Stage, Turn, blink},
};

const MOST_REBUILDS: usize = 5;
const BETWEEN_TRIES: Duration = Duration::from_millis(4);
const A_FRAME_OF_PROGRESS: Duration = Duration::from_millis(16);

pub struct Artist {
    pub canvas: Canvas,
    pub fonts: Arc<Fonts>,
    pub wanted: Wanted,
    pub stage: Arc<Stage>,
    pub herald: Herald,
    pub wants_the_time: bool,
}

struct Drawing {
    renderer: Renderer,
    written: u64,
    view: View,
    viewed: Option<TabId>,
    glide: CursorGlide,
    meter: Meter,
    mover: Mover,
    drawn: Vec<Shape>,
    placed: Vec<Shape>,
    wakes_at: Option<Instant>,
}

pub fn draw(artist: Artist, instance: Receiver<vibeterm_vk::Result<Instance>>) -> Receiver<()> {
    let (over, is_over) = channel();

    thread::spawn(move || {
        if let Err(error) = artist.draw_until_the_end(&instance) {
            artist.herald.tell(News::CannotDraw(error));
        }

        drop(artist);

        let _ = over.send(());
    });

    is_over
}

impl Artist {
    fn draw_until_the_end(&self, instance: &Receiver<vibeterm_vk::Result<Instance>>) -> Result<()> {
        let mut drawing: Option<Drawing> = None;
        let mut rebuilds = 0;

        while let Some(turn) = self
            .stage
            .next(drawing.as_ref().and_then(|drawing| drawing.wakes_at))
        {
            let drawn = match &mut drawing {
                Some(drawing) => drawing.draw(&turn, self),

                None => {
                    let instance = instance.recv().unwrap_or_else(|_| Instance::open())?;
                    let made = drawing.insert(self.begin(instance, &turn.frame)?);

                    made.draw(&turn, self)
                }
            };

            match drawn {
                Ok(()) => rebuilds = 0,

                Err(vibeterm_render::Error::Vulkan(error))
                    if error.is_mended_by_a_new_device() && rebuilds < MOST_REBUILDS =>
                {
                    tracing::warn!(error = &error as &dyn std::error::Error, "drawing anew");
                    rebuilds += 1;
                    drawing = None;
                    self.stage.draw_again();
                }

                Err(error) => return Err(error.into()),
            }
        }

        Ok(())
    }

    fn begin(&self, instance: Instance, frame: &Frame) -> Result<Drawing> {
        let painter = Painter::on_a_window(
            instance,
            self.canvas.connection(),
            self.canvas.surface(),
            frame.size,
            &self.wanted,
        )?;
        let writing = &frame.writing;

        if !painter.is_see_through() {
            self.herald.tell(News::IsOpaque);
        }

        tracing::info!(device = painter.adapter().name, "drawing begins");

        let renderer = Renderer::new(painter, &self.fonts, &writing.hand);
        let metrics = renderer.metrics();

        Ok(Drawing {
            written: writing.serial,
            view: View::new(vibeterm_core::GridSize::CLASSIC, metrics.cell),
            viewed: None,
            glide: CursorGlide::default(),
            meter: Meter::default(),
            mover: Mover::default(),
            drawn: Vec::new(),
            placed: Vec::new(),
            wakes_at: None,
            renderer,
        })
    }
}

impl Drawing {
    fn draw(&mut self, turn: &Turn, artist: &Artist) -> vibeterm_render::Result<()> {
        let frame = &*turn.frame;
        let writing = &frame.writing;

        if self.written != writing.serial {
            self.written = writing.serial;
            self.renderer.write_with(&artist.fonts, &writing.hand);
        }

        let now = Instant::now();

        self.wakes_at = None;

        self.look(frame, now);
        self.place(frame, now);

        let cursor_path = self.cursor_path(frame, now);
        let cursor = self.cursor(turn, now, cursor_path.is_some());

        if self.view.is_moving || cursor_path.is_some() {
            self.wake_at(now);
        }

        artist
            .canvas
            .prepare(&frame.shown, artist.wants_the_time && turn.is_an_answer);

        let painted = self.renderer.paint(&Scene {
            size: frame.size,
            window: frame.window,
            radius: frame.radius,
            shadow: frame.shadow,
            opacity: frame.opacity,
            wear: &frame.wear,
            selection: frame.selection,
            screen: frame.screen.as_ref().map(|screen| Screen {
                view: &self.view,
                on: screen.on,
                cursor,
                cursor_path,
                marks: screen.marks,
                composing: &screen.composing,
            }),
            shapes: &self.placed,
        })?;

        if painted != Painted::Shown {
            self.renderer.painter().resize(frame.size)?;
        }

        if painted == Painted::NotShown {
            thread::sleep(BETWEEN_TRIES);
            artist.stage.draw_again();
        }

        Ok(())
    }

    fn wake_at(&mut self, at: Instant) {
        self.wakes_at = Some(self.wakes_at.map_or(at, |sooner| sooner.min(at)));
    }

    fn look(&mut self, frame: &Frame, now: Instant) {
        self.drawn.clear();

        let Some(screen) = &frame.screen else {
            self.viewed = None;
            self.view.is_moving = false;
            return;
        };

        if self.viewed != Some(screen.shell.tab) {
            self.viewed = Some(screen.shell.tab);
            self.view.look_again_at_all();
            self.glide.forget();
            self.meter = Meter::default();
        }

        self.view.glides_at = (frame.motions.scrolls && !frame.motions.is_still).then_some(now);

        self.view.follows_commands = screen
            .marks
            .is_some_and(|marks| marks.design == Design::Hairline);

        screen.shell.look(&mut self.view, screen.pointed.as_ref());

        let mut sketch = Sketch {
            wear: &frame.wear,
            measure: &frame.measure,
            shapes: std::mem::take(&mut self.drawn),
        };

        let is_metered = screen.track.as_ref().is_some_and(|track| {
            self.meter.draw(
                frame.working,
                track,
                now,
                frame.motions.is_still,
                &mut sketch,
            )
        });

        screen.scrollbar.draw(
            &Position {
                lines_above: self.view.lines_above,
                lines_kept: self.view.lines_kept,
                rows: usize::from(self.view.size.rows.get()),
                failed: if screen.marks.is_some() {
                    &self.view.failed
                } else {
                    &[]
                },
            },
            &mut sketch,
        );

        self.drawn = sketch.shapes;

        if is_metered {
            self.wake_at(now + A_FRAME_OF_PROGRESS);
        }
    }

    fn place(&mut self, frame: &Frame, now: Instant) {
        self.placed.clear();
        self.placed.append(&mut self.drawn);

        let wakes_at =
            self.mover
                .place(&frame.shapes, now, frame.motions.is_still, &mut self.placed);

        if let Some(wakes_at) = wakes_at {
            self.wake_at(wakes_at);
        }
    }

    fn cursor_path(&mut self, frame: &Frame, now: Instant) -> Option<CursorPath> {
        let cursor = self.view.cursor.filter(|_| {
            frame.screen.is_some()
                && frame.is_focused
                && !frame.motions.is_still
                && self.view.lines_above == 0.0
        });

        let Some(cursor) = cursor else {
            self.glide.forget();
            return None;
        };
        let cell = self.view.cell;

        let at = (
            f32::from(cursor.at.column) * cell.width.get() as f32,
            f32::from(cursor.at.row) * cell.height.get() as f32,
        );

        self.glide
            .go_to(at, cell.width.get() as f32, frame.motions.cursor, now)
    }

    fn cursor(&mut self, turn: &Turn, now: Instant, is_moving: bool) -> CursorLook {
        if !turn.frame.is_focused {
            return CursorLook::Hollow;
        }

        let blinks =
            turn.frame.screen.is_some() && self.view.cursor.is_some_and(|cursor| cursor.blinks);

        if !blinks || is_moving {
            return CursorLook::Solid;
        }

        let (is_shown, next) = blink(turn.struck, now);

        if let Some(next) = next {
            self.wake_at(next);
        }

        if is_shown {
            CursorLook::Solid
        } else {
            CursorLook::Hidden
        }
    }
}
