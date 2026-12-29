use std::{
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

use vibeterm_font::Fonts;
use vibeterm_render::{CursorLook, Renderer, Scene, Screen};
use vibeterm_ui::{Shape, Sketch, TabId, draw_position};
use vibeterm_vk::{Instance, Painted, Painter, Wanted};
use vibeterm_vt::View;
use vibeterm_wayland::Canvas;

use crate::{
    error::Result,
    news::{Herald, News},
    stage::{Frame, Stage, Turn, blink},
};

const MOST_REBUILDS: usize = 5;
const BETWEEN_TRIES: Duration = Duration::from_millis(4);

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
    blinks_at: Option<Instant>,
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
            .next(drawing.as_ref().and_then(|drawing| drawing.blinks_at))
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

        let renderer = Renderer::new(
            painter,
            &self.fonts,
            writing.typeface.clone(),
            writing.pixels,
            writing.scale,
        );
        let metrics = renderer.metrics();

        Ok(Drawing {
            written: writing.serial,
            view: View::new(vibeterm_core::GridSize::CLASSIC, metrics.cell),
            viewed: None,
            blinks_at: None,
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
            self.renderer.write_with(
                &artist.fonts,
                writing.typeface.clone(),
                writing.pixels,
                writing.scale,
            );
        }

        let shapes = self.look(frame);
        let cursor = self.cursor(turn);

        artist.canvas.prepare(&frame.shown, artist.wants_the_time);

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
                composing: &screen.composing,
            }),
            shapes: shapes.as_deref().unwrap_or(&frame.shapes),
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

    fn look(&mut self, frame: &Frame) -> Option<Vec<Shape>> {
        let Some(screen) = &frame.screen else {
            self.viewed = None;
            return None;
        };

        if self.viewed != Some(screen.shell.tab) {
            self.viewed = Some(screen.shell.tab);
            self.view.look_again_at_all();
        }

        screen.shell.look(&mut self.view, screen.pointed.as_ref());

        if self.view.lines_above == 0 {
            return None;
        }

        let mut sketch = Sketch::new(&frame.wear, &frame.measure);

        draw_position(
            screen.within,
            self.view.lines_above,
            self.view.lines_kept,
            usize::from(self.view.size.rows.get()),
            &mut sketch,
        );
        sketch.shapes.extend_from_slice(&frame.shapes);

        Some(sketch.shapes)
    }

    fn cursor(&mut self, turn: &Turn) -> CursorLook {
        self.blinks_at = None;

        if !turn.frame.is_focused {
            return CursorLook::Hollow;
        }

        let blinks =
            turn.frame.screen.is_some() && self.view.cursor.is_some_and(|cursor| cursor.blinks);

        if !blinks {
            return CursorLook::Solid;
        }

        let (is_shown, next) = blink(turn.struck, Instant::now());

        self.blinks_at = next;

        if is_shown {
            CursorLook::Solid
        } else {
            CursorLook::Hidden
        }
    }
}
