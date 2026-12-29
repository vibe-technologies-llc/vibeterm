use std::{
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

use vibeterm_core::{CellSize, GridSize};
use vibeterm_font::Fonts;
use vibeterm_render::{CursorLook, CursorPath, Renderer, Scene, Screen};
use vibeterm_ui::{
    COMES, Design, Meter, Moment, Mover, PaneId, Position, Shape, Sketch, Spring, Stand,
};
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
const FIRST_STEP: f32 = 0.008;
const LONGEST_STEP: f32 = 0.05;

pub type Making = Receiver<vibeterm_vk::Result<Instance>>;

pub struct Artist {
    pub canvas: Canvas,
    pub fonts: Arc<Fonts>,
    pub wanted: Wanted,
    pub stage: Arc<Stage>,
    pub herald: Herald,
    pub wants_the_time: bool,
}

struct Seat {
    view: View,
    viewed: Option<PaneId>,
    glide: CursorGlide,
    meter: Meter,
}

struct Drawing {
    renderer: Renderer,
    written: u64,
    seats: Vec<Seat>,
    mover: Mover,
    drawn: Vec<Shape>,
    presence: Spring,
    last: Option<Instant>,
    wakes_at: Option<Instant>,
}

pub fn instance_in_the_making() -> Making {
    let (opened, instance) = channel();

    thread::spawn(move || {
        let _ = opened.send(Instance::open().inspect(|instance| {
            let _ = instance.adapters();
        }));
    });

    instance
}

pub fn draw(artist: Artist, instance: Making) -> Receiver<()> {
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
    fn draw_until_the_end(&self, instance: &Making) -> Result<()> {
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
            seats: vec![Seat::new(metrics.cell)],
            mover: Mover::default(),
            drawn: Vec::new(),
            presence: Spring::resting(1.0),
            last: None,
            wakes_at: None,
            renderer,
        })
    }
}

impl Seat {
    fn new(cell: CellSize) -> Self {
        Self {
            view: View::new(GridSize::CLASSIC, cell),
            viewed: None,
            glide: CursorGlide::default(),
            meter: Meter::default(),
        }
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

        let cursors = self.cursors(turn, now);
        let is_moving = cursors.iter().any(|(_, path)| path.is_some())
            || self
                .seats
                .iter()
                .any(|seat| seat.viewed.is_some() && seat.view.is_moving);

        if is_moving {
            self.wake_at(now);
        }

        self.show_through(frame, now, artist);
        artist
            .canvas
            .prepare(&frame.shown, artist.wants_the_time && turn.is_an_answer);

        let screens: Vec<Screen<'_>> = frame
            .screens
            .iter()
            .zip(&self.seats)
            .zip(cursors)
            .map(|((screen, seat), (cursor, cursor_path))| Screen {
                view: &seat.view,
                on: screen.on,
                within: screen.within,
                cursor,
                cursor_path,
                marks: screen.marks,
                composing: &screen.composing,
            })
            .collect();

        let painted = self.renderer.paint(&Scene {
            size: frame.size,
            window: frame.window,
            radius: frame.radius,
            shadow: frame.shadow,
            opacity: frame.opacity,
            wear: &frame.wear,
            selection: frame.selection,
            screens: &screens,
            shapes: self.mover.placed(),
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

    fn show_through(&mut self, frame: &Frame, now: Instant, artist: &Artist) {
        const NEAR: f32 = 0.004;

        let to = if frame.is_hidden { 0.0 } else { 1.0 };

        if self.presence.at == to {
            self.last = None;
            return;
        }

        let step = self.last.replace(now).map_or(FIRST_STEP, |last| {
            (now - last).as_secs_f32().min(LONGEST_STEP)
        });

        if frame.motions.is_still {
            self.presence = Spring::resting(to);
        } else if self.presence.go(to, step, COMES, NEAR) {
            self.wake_at(now);
        }

        artist.canvas.show_through(self.presence.at);
    }

    fn wake_at(&mut self, at: Instant) {
        self.wakes_at = Some(self.wakes_at.map_or(at, |sooner| sooner.min(at)));
    }

    fn look(&mut self, frame: &Frame, now: Instant) {
        self.drawn.clear();
        self.seats.truncate(frame.screens.len().max(1));

        while self.seats.len() < frame.screens.len() {
            self.seats.push(Seat::new(self.renderer.metrics().cell));
        }

        if frame.screens.is_empty() {
            self.seats[0].viewed = None;
        }

        for place in 0..frame.screens.len() {
            self.look_at(place, frame, now);
        }
    }

    fn look_at(&mut self, place: usize, frame: &Frame, now: Instant) {
        let screen = &frame.screens[place];
        let seat = &mut self.seats[place];

        let is_new = seat.viewed != Some(screen.shell.pane);

        if is_new {
            seat.viewed = Some(screen.shell.pane);
            seat.view.look_again_at_all();
            seat.glide.forget();
            seat.meter = Meter::default();
        }

        seat.view.glides_at = (frame.motions.scrolls && !frame.motions.is_still).then_some(now);

        seat.view.follows_commands = screen
            .marks
            .is_some_and(|marks| marks.design == Design::Hairline);

        let looks_again_at = screen.shell.look(
            &mut seat.view,
            screen.pointed.as_ref(),
            is_new || screen.has_the_keys,
        );

        let mut sketch = Sketch {
            wear: &frame.wear,
            measure: &frame.measure,
            shapes: std::mem::take(&mut self.drawn),
            clip: None,
        };

        let is_metered = screen.track.as_ref().is_some_and(|track| {
            seat.meter.draw(
                screen.working,
                track,
                now,
                frame.motions.is_still,
                &mut sketch,
            )
        });

        screen.scrollbar.draw(
            &Position {
                lines_above: seat.view.lines_above,
                lines_kept: seat.view.lines_kept,
                rows: usize::from(seat.view.size.rows.get()),
                failed: if screen.marks.is_some() {
                    &seat.view.failed
                } else {
                    &[]
                },
            },
            &mut sketch,
        );

        self.drawn = sketch.shapes;

        if let Some(at) = looks_again_at {
            self.wake_at(at);
        }

        if is_metered {
            self.wake_at(now + A_FRAME_OF_PROGRESS);
        }
    }

    fn place(&mut self, frame: &Frame, now: Instant) {
        let wakes_at = self.mover.place(
            self.drawn.iter().chain(&frame.shapes),
            Moment {
                now,
                is_still: frame.motions.is_still,
                stand: Stand {
                    size: frame.size,
                    scale: frame.writing.hand.scale,
                    design: frame.design,
                },
            },
        );

        if let Some(wakes_at) = wakes_at {
            self.wake_at(wakes_at);
        }
    }

    fn cursors(&mut self, turn: &Turn, now: Instant) -> Vec<(CursorLook, Option<CursorPath>)> {
        (0..turn.frame.screens.len())
            .map(|place| {
                let path = self.cursor_path(place, &turn.frame, now);

                (self.cursor(place, turn, now, path.is_some()), path)
            })
            .collect()
    }

    fn cursor_path(&mut self, place: usize, frame: &Frame, now: Instant) -> Option<CursorPath> {
        let seat = &mut self.seats[place];
        let cursor = seat.view.cursor.filter(|_| {
            frame.is_focused
                && frame.screens[place].has_the_keys
                && !frame.motions.is_still
                && seat.view.lines_above == 0.0
        });

        let Some(cursor) = cursor else {
            seat.glide.forget();
            return None;
        };
        let cell = seat.view.cell;

        let at = (
            f32::from(cursor.at.column) * cell.width.get() as f32,
            f32::from(cursor.at.row) * cell.height.get() as f32,
        );

        seat.glide
            .go_to(at, cell.width.get() as f32, frame.motions.cursor, now)
    }

    fn cursor(&mut self, place: usize, turn: &Turn, now: Instant, is_moving: bool) -> CursorLook {
        if !turn.frame.is_focused || !turn.frame.screens[place].has_the_keys {
            return CursorLook::Hollow;
        }

        let blinks = self.seats[place]
            .view
            .cursor
            .is_some_and(|cursor| cursor.blinks);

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
