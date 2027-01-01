use std::{
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

use vibeterm_config::CursorMotion;
use vibeterm_core::{CellSize, GridSize};
use vibeterm_font::Fonts;
use vibeterm_render::{CursorLook, CursorPath, Renderer, Scene, Screen, spoken};
use vibeterm_ui::{
    CARD_RADIUS, COMES, Entrance, Moment, Mover, OutOfSight, PaneId, Position, Rect, Secret, Shape,
    Sketch, Spring, Stand, Stirred, mixed, opacity_seen_as,
};
use vibeterm_vk::{Painted, Painter, Primed, Wanted};
use vibeterm_vt::{Colours, CommandSeen, Hidden, View};
use vibeterm_wayland::Canvas;

use crate::{
    beginning::Making,
    bell::wash,
    crew,
    error::{Error, Result},
    layout::EDGE,
    mending::{Fault, Mending, Step},
    motion::CursorGlide,
    news::{Herald, News},
    stage::{Call, Frame, OnScreen, Stage, Turn, Wake, blink},
};

const BETWEEN_TRIES: Duration = Duration::from_millis(4);
const FIRST_STEP: f32 = 0.008;
const LONGEST_STEP: f32 = 0.05;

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
    stirred: Stirred,
}

struct Leaving {
    seat: Seat,
    screen: OnScreen,
}

struct Drawing {
    renderer: Renderer,
    written: u64,
    seats: Vec<Seat>,
    leaving: Vec<Leaving>,
    before: Option<Arc<Frame>>,
    has_faded: bool,
    mover: Mover,
    drawn: Vec<Shape>,
    presence: Spring,
    last: Option<Instant>,
    wakes_at: Option<Instant>,
}

pub fn draw(mut artist: Artist, making: Making) -> Receiver<()> {
    let (over, is_over) = channel();

    crew::set_to(move || {
        if let Err(error) = artist.draw_until_the_end(&making) {
            artist.herald.tell(News::CannotDraw(error));
        }

        drop(making);
        drop(artist);

        let _ = over.send(());
    });

    is_over
}

impl Artist {
    fn draw_until_the_end(&mut self, making: &Making) -> Result<()> {
        let mut drawing: Option<Drawing> = None;
        let mut mending = Mending::default();
        let mut retry_at: Option<Instant> = None;

        while let Some(call) = self.stage.next(match retry_at.take() {
            Some(at) => Wake::RetryAt(at),
            None => Wake::WhenReady(drawing.as_ref().and_then(|drawing| drawing.wakes_at)),
        }) {
            let Call::Draw(turn) = call else {
                if let Some(drawing) = &mut drawing {
                    drawing.rouse();
                }

                continue;
            };

            let drawn = match &mut drawing {
                Some(drawing) => drawing.draw(&turn, self).map_err(Error::from),

                None => making
                    .primed(&self.canvas, &self.wanted)
                    .map_err(Error::from)
                    .and_then(|primed| self.begin(primed, &turn.frame))
                    .and_then(|made| Ok(drawing.insert(made).draw(&turn, self)?)),
            };

            match drawn {
                Ok(Painted::NotInTime) => {
                    retry_at = Some(Instant::now() + mending.wait_longer());
                }

                Ok(_) => {
                    mending.went_well();
                }

                Err(error) => match mending.after(Fault::of(&error)) {
                    Step::GoOn => {}

                    Step::PassOver(wait) => {
                        tracing::warn!(
                            error = &error as &dyn std::error::Error,
                            ?wait,
                            "passing over a frame"
                        );

                        if let Some(drawing) = &mut drawing {
                            drawing.pass_over();
                        }

                        retry_at = Some(Instant::now() + wait);
                    }

                    Step::BuildAnew(wait) => {
                        tracing::warn!(
                            error = &error as &dyn std::error::Error,
                            ?wait,
                            "drawing anew"
                        );
                        drawing = None;
                        retry_at = Some(Instant::now() + wait);
                    }

                    Step::GiveUp => return Err(error),
                },
            }
        }

        Ok(())
    }

    fn begin(&self, primed: Primed, frame: &Frame) -> Result<Drawing> {
        let painter = Painter::on_a_window(primed, frame.size)?;
        let writing = &frame.writing;

        if !painter.is_see_through() {
            self.herald.tell(News::IsOpaque);
        }

        tracing::info!(device = painter.adapter().name, "drawing begins");

        let renderer = Renderer::new(painter, &self.fonts, &writing.hand);
        Ok(Drawing {
            written: writing.serial,
            seats: Vec::new(),
            leaving: Vec::new(),
            before: None,
            has_faded: false,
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
            stirred: Stirred::default(),
        }
    }
}

impl Drawing {
    fn draw(&mut self, turn: &Turn, artist: &mut Artist) -> vibeterm_render::Result<Painted> {
        self.renderer.painter().wait()?;

        let now = Instant::now();

        self.wakes_at = None;

        let meanwhile = self.until_a_shell_writes(turn, now);
        let turn = meanwhile.as_ref().unwrap_or(turn);
        let frame = &*turn.frame;
        let writing = &frame.writing;

        if self.written != writing.serial {
            self.written = writing.serial;
            self.renderer.write_with(&artist.fonts, &writing.hand);
        }

        self.mover.begin(&frame.tiles, moment_of(frame, now));
        self.look(frame, now);
        self.place(frame, now);

        let own_colours = self.fade(frame);

        let cursors = self.cursors(turn, now);
        let is_moving = cursors.iter().any(|(_, path)| path.is_some())
            || self.seats.iter().any(|seat| seat.view.is_moving);

        if is_moving {
            self.wake_at(now);
        }

        self.show_through(frame, now, artist);
        artist
            .canvas
            .prepare(&frame.shown, artist.wants_the_time && turn.is_an_answer);

        let leaving = self
            .leaving
            .iter()
            .map(|leaving| (&leaving.screen, &leaving.seat, (CursorLook::Hidden, None)));
        let here = frame
            .screens
            .iter()
            .zip(&self.seats)
            .zip(cursors)
            .map(|((screen, seat), cursor)| (screen, seat, cursor));

        let mut screens: Vec<Screen<'_>> = leaving
            .chain(here)
            .map(|(screen, seat, (cursor, cursor_path))| {
                let tile = self.mover.tile_of(screen.shell.pane);

                Screen {
                    view: &seat.view,
                    on: screen.on,
                    within: screen.within,
                    shown: tile.map_or(screen.within, |tile| {
                        tile.shown.moved(frame.window.x, frame.window.y)
                    }),
                    moved: tile.map_or((0.0, 0.0), |tile| tile.moved),
                    veil: tile.map_or(0.0, |tile| tile.veil),
                    dim: tile.map_or(0.0, |tile| tile.dim),
                    lit: tile.map_or(0.0, |tile| tile.lit),
                    together: tile.map_or(0.0, |tile| tile.together),
                    is_over: tile.is_some_and(|tile| tile.is_over),
                    cursor,
                    cursor_path,
                    marks: screen.marks,
                    composing: &screen.composing,
                }
            })
            .collect();

        screens.sort_by_key(|screen| screen.is_over);

        let painted = self.renderer.paint(&Scene {
            size: frame.size,
            window: frame.window,
            radius: frame.radius,
            shadow: frame.shadow,
            opacity: frame.opacity,
            carded: self.mover.carded(),
            wear: &frame.wear,
            screens: &screens,
            shapes: self.mover.placed(),
        });

        let seats = self.leaving.iter_mut().map(|leaving| &mut leaving.seat);

        for (seat, colours) in seats.chain(&mut self.seats).zip(own_colours) {
            seat.view.colours = colours;
        }

        let painted = painted?;

        if painted == Painted::NotInTime {
            return Ok(painted);
        }

        if artist.wants_the_time && turn.is_an_answer {
            artist.herald.tell(News::HandedOver { at: Instant::now() });
        }

        self.before = Some(Arc::clone(&turn.frame));

        if painted != Painted::Shown {
            self.renderer.painter().resize(frame.size)?;
        }

        if painted == Painted::NotShown {
            thread::sleep(BETWEEN_TRIES);
            artist.stage.draw_again();
        }

        if self.renderer.wants_another_frame() {
            artist.stage.draw_again();
        }

        Ok(painted)
    }

    fn rouse(&mut self) {
        if let Err(error) = self.renderer.painter().rouse() {
            tracing::debug!(
                error = &error as &dyn std::error::Error,
                "the device was not roused"
            );
        }
    }

    fn pass_over(&mut self) {
        self.renderer.draw_all_again();

        let _ = self.renderer.drop_unseen_pictures();
    }

    fn until_a_shell_writes(&mut self, turn: &Turn, now: Instant) -> Option<Turn> {
        let frame = &turn.frame;
        let before = self.before.as_ref().filter(|before| {
            before.size == frame.size
                && before.window == frame.window
                && before.writing.serial == frame.writing.serial
        })?;

        let was_here = |pane: PaneId| {
            before
                .screens
                .iter()
                .any(|screen| screen.shell.pane == pane)
        };

        if before.screens.is_empty()
            || frame
                .screens
                .iter()
                .any(|screen| was_here(screen.shell.pane))
        {
            return None;
        }

        let until = frame
            .screens
            .iter()
            .map(|screen| screen.shell.has_until_to_write(now))
            .collect::<Option<Vec<_>>>()?
            .into_iter()
            .max()?;
        let meanwhile = Frame {
            screens: before.screens.clone(),
            tiles: before.tiles.clone(),
            ..Frame::clone(frame)
        };

        self.wake_at(until);

        Some(Turn {
            frame: Arc::new(meanwhile),
            ..turn.clone()
        })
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
        self.seat(frame);

        for place in 0..frame.screens.len() {
            self.look_at(place, frame, now);
        }
    }

    fn seat(&mut self, frame: &Frame) {
        let is_here = |pane: PaneId| frame.screens.iter().any(|screen| screen.shell.pane == pane);
        let is_as_before = self.seats.len() == frame.screens.len()
            && self
                .seats
                .iter()
                .zip(&frame.screens)
                .all(|(seat, screen)| seat.viewed == Some(screen.shell.pane));

        self.leaving.retain(|leaving| {
            let pane = leaving.screen.shell.pane;

            !is_here(pane) && self.mover.tile_of(pane).is_some()
        });

        if is_as_before {
            return;
        }

        let mut seats = std::mem::take(&mut self.seats);
        let before = self.before.take();

        let gone = seats.extract_if(.., |seat| {
            seat.viewed
                .is_some_and(|pane| !is_here(pane) && self.mover.tile_of(pane).is_some())
        });

        for seat in gone {
            let screen = before
                .iter()
                .flat_map(|before| &before.screens)
                .find(|screen| seat.viewed == Some(screen.shell.pane))
                .cloned();

            self.leaving
                .extend(screen.map(|screen| Leaving { seat, screen }));
        }

        let (mut known, mut spare): (Vec<Seat>, Vec<Seat>) = seats
            .into_iter()
            .partition(|seat| seat.viewed.is_some_and(is_here));

        for screen in &frame.screens {
            let place = known
                .iter()
                .position(|seat| seat.viewed == Some(screen.shell.pane));

            self.seats.push(match place {
                Some(place) => known.swap_remove(place),
                None => spare
                    .pop()
                    .unwrap_or_else(|| Seat::new(self.renderer.metrics().cell)),
            });
        }
    }

    fn fade(&mut self, frame: &Frame) -> Vec<Colours> {
        let Some(fade) = &frame.fade else {
            if std::mem::take(&mut self.has_faded) {
                self.renderer.draw_all_again();
            }

            return Vec::new();
        };

        self.has_faded = true;
        self.renderer.draw_all_again();

        let left = 1.0 - fade.share;
        let seats = self.leaving.iter_mut().map(|leaving| &mut leaving.seat);

        seats
            .chain(&mut self.seats)
            .map(|seat| {
                let own = seat.view.colours.clone();

                seat.view
                    .colours
                    .mixed_into(&fade.from, |to, from| mixed(to, from, left));
                own
            })
            .collect()
    }

    fn look_at(&mut self, place: usize, frame: &Frame, now: Instant) {
        let screen = &frame.screens[place];
        let seat = &mut self.seats[place];

        let is_new = seat.viewed != Some(screen.shell.pane);

        if is_new {
            seat.viewed = Some(screen.shell.pane);
            seat.view.look_again_at_all();
            seat.glide.forget();
            seat.stirred = Stirred::default();
        }

        seat.view.glides_at = (frame.motions.scrolls && !frame.motions.is_still).then_some(now);

        let looks_again_at = screen.shell.look(
            &mut seat.view,
            screen.pointed.as_ref(),
            screen.secret.as_ref().map(hidden_by).as_ref(),
            is_new || screen.has_the_keys,
        );

        let mut sketch = Sketch {
            wear: &frame.wear,
            measure: &frame.measure,
            shapes: std::mem::take(&mut self.drawn),
            clip: None,
            composing: "",
            typed_at: None,
        };

        sketch.enter(Entrance::PaneEdge(screen.shell.pane), (0.0, 0.0));

        with_what_is_out_of_sight(
            seat.view.command.as_ref(),
            seat.view.new_lines_below,
            |out| screen.reading.draw(out, &mut sketch),
        );

        if let Some(line) = screen.production {
            sketch.fill(line, frame.wear.danger, line.height / 2.0);
        }

        let bar_hides_at = screen.scrollbar.draw(
            &Position {
                first_line: seat.view.first_line,
                lines_above: seat.view.lines_above,
                lines_kept: seat.view.lines_kept,
                rows: usize::from(seat.view.size.rows.get()),
                failed: if screen.marks.is_some() {
                    &seat.view.failed
                } else {
                    &[]
                },
            },
            &mut seat.stirred,
            now,
            &mut sketch,
        );

        draw_over_the_text(screen, &seat.view, &mut sketch);

        let washes_again_at = wash_over(screen, frame, now, &mut sketch);

        sketch.entered();
        self.drawn = sketch.shapes;

        if let Some(at) = looks_again_at {
            self.wake_at(at);
        }

        if let Some(at) = bar_hides_at {
            self.wake_at(at);
        }

        if let Some(at) = washes_again_at {
            self.wake_at(at);
        }
    }

    fn place(&mut self, frame: &Frame, now: Instant) {
        let wakes_at = self.mover.place(
            self.drawn.iter().chain(&frame.shapes),
            moment_of(frame, now),
        );

        if let Some(wakes_at) = wakes_at {
            self.wake_at(wakes_at);
        }
    }

    fn cursors(&mut self, turn: &Turn, now: Instant) -> Vec<(CursorLook, Option<CursorPath>)> {
        (0..turn.frame.screens.len())
            .map(|place| {
                let path = self.cursor_path(place, turn, now);

                (self.cursor(place, turn, now, path.is_some()), path)
            })
            .collect()
    }

    fn cursor_path(&mut self, place: usize, turn: &Turn, now: Instant) -> Option<CursorPath> {
        const LED_BY_A_KEY_FOR: Duration = Duration::from_millis(300);

        let frame = &turn.frame;
        let seat = &mut self.seats[place];
        let has_arrived = self
            .mover
            .tile_of(frame.screens[place].shell.pane)
            .is_none_or(|tile| tile.moved == (0.0, 0.0) && tile.veil == 0.0);

        let cursor = seat.view.cursor.filter(|_| {
            has_arrived
                && frame.is_focused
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

        let longest = if frame.motions.cursor == CursorMotion::None {
            None
        } else {
            longest_wait_for_a_prompt(&seat.view, cursor.at)
        };

        if let Some(waiting) = seat.glide.wait_for_a_prompt(longest, at, now) {
            return Some(waiting);
        }

        let shell = &frame.screens[place].shell;
        let is_only_written = shell.takes_whole_lines()
            || shell.is_led_elsewhere()
                && now.saturating_duration_since(turn.struck) > LED_BY_A_KEY_FOR;

        if is_only_written && frame.motions.cursor != CursorMotion::None {
            return seat
                .glide
                .follow_what_is_written(at, cell.width.get() as f32, now);
        }

        seat.glide.go_to(
            at,
            cell.width.get() as f32,
            frame.motions.cursor,
            frame.motions.speed,
            now,
        )
    }

    fn cursor(&mut self, place: usize, turn: &Turn, now: Instant, is_moving: bool) -> CursorLook {
        let screen = &turn.frame.screens[place];

        if !turn.frame.is_focused || !screen.has_the_keys {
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

fn longest_wait_for_a_prompt(view: &View, at: vibeterm_core::Position) -> Option<Duration> {
    const ON_A_CLEARED_SCREEN: Duration = Duration::from_millis(150);
    const ON_A_NEW_LINE: Duration = Duration::from_millis(40);

    let is_blank = |row: u16| {
        view.rows
            .get(usize::from(row))
            .is_none_or(|seen| seen.row.is_blank())
    };

    if view.is_alternate || at.column != 0 || !is_blank(at.row) {
        return None;
    }

    if at.row == 0 && (0..view.size.rows.get()).all(is_blank) {
        return Some(ON_A_CLEARED_SCREEN);
    }

    Some(ON_A_NEW_LINE)
}

const fn moment_of(frame: &Frame, now: Instant) -> Moment {
    Moment {
        now,
        is_still: frame.motions.is_still,
        stand: Stand {
            size: frame.size,
            scale: frame.writing.hand.scale,
        },
    }
}

fn hidden_by(secret: &Secret) -> Hidden<'_> {
    Hidden {
        line: secret.line,
        asked: &secret.asked,
        letters: secret.letters,
        warning: secret.has_caps_lock.then_some("Caps Lock is on"),
    }
}

pub fn with_what_is_out_of_sight<R>(
    command: Option<&CommandSeen>,
    new_lines: usize,
    done: impl FnOnce(&OutOfSight<'_>) -> R,
) -> R {
    let ended = command.and_then(|command| command.ended);
    let took = ended
        .filter(|ended| ended.tenths > 0)
        .map(|ended| spoken(ended.tenths))
        .unwrap_or_default();

    done(&OutOfSight {
        command: command.map(|command| command.text.as_str()),
        took: &took,
        failed_with: ended.map(|ended| ended.code).filter(|code| *code != 0),
        new_lines,
    })
}

fn wash_over(
    screen: &OnScreen,
    frame: &Frame,
    now: Instant,
    sketch: &mut Sketch<'_>,
) -> Option<Instant> {
    let wash = wash(screen.flash?, now, frame.motions.is_still)?;
    let corner = if frame.tiles.has_cards {
        frame.measure.of(CARD_RADIUS - EDGE)
    } else {
        0.0
    };

    wash_the_body(screen.within, frame.window, corner, wash.strength, sketch);
    Some(wash.changes_at)
}

fn wash_the_body(within: Rect, window: Rect, corner: f32, strength: f32, sketch: &mut Sketch<'_>) {
    let body = within.moved(-window.x, -window.y);
    let from_above_its_top = Rect {
        y: body.y - corner,
        height: body.height + corner,
        ..body
    };

    let outer = sketch.clip_within(body);

    let accent = sketch.wear.accent;
    let opacity = opacity_seen_as(accent, sketch.wear.ground, strength);

    sketch.faded(from_above_its_top, accent, opacity, corner);
    sketch.clip_to(outer);
}

fn draw_over_the_text(screen: &OnScreen, view: &View, sketch: &mut Sketch<'_>) {
    let OnScreen {
        cells,
        labels,
        secret,
        ..
    } = screen;
    let width = view.cell.width.get() as f32;
    let height = view.cell.height.get() as f32;

    let row_of = |line: u64| {
        let row = line.checked_sub(view.first_line)?;

        (row < view.rows.len() as u64).then_some(Rect {
            y: cells.y + row as f32 * height - view.shift as f32,
            height,
            ..*cells
        })
    };

    for label in labels {
        if let Some(row) = row_of(label.line) {
            let cell = Rect {
                x: row.x + f32::from(label.column) * width,
                width,
                ..row
            };

            label.draw(cell, sketch);
        }
    }

    if let Some((secret, row)) = secret
        .as_ref()
        .and_then(|secret| Some((secret, row_of(secret.line)?)))
    {
        secret.draw(row, width, sketch);
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_theme::Catalog;
    use vibeterm_ui::{Measure, Rect, Shape, Sketch, Wear};

    use super::wash_the_body;

    #[test]
    fn a_wash_covers_the_body_of_its_pane_in_a_window_with_a_shadow_around_it() {
        const CORNER: f32 = 8.0;

        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(catalog.names().next().unwrap()).unwrap());
        let measure = Measure::like(1.0, 8.0, 17.0);
        let window = Rect::new(24.0, 24.0, 800.0, 600.0);
        let body = Rect::new(2.0, 60.0, 396.0, 538.0);

        let mut sketch = Sketch::new(&wear, &measure);

        wash_the_body(
            body.moved(window.x, window.y),
            window,
            CORNER,
            0.1,
            &mut sketch,
        );

        let [
            Shape::ClipTo(clip),
            Shape::Fill { rect, radius, .. },
            Shape::ClipTo(None),
        ] = sketch.shapes[..]
        else {
            panic!("{:?}", sketch.shapes);
        };

        assert_eq!(clip, Some(body));
        assert_eq!(rect.shared_with(&body), body);
        assert_eq!((rect.x, rect.right()), (body.x, body.right()));
        assert_eq!((rect.bottom(), rect.y), (body.bottom(), body.y - CORNER));
        assert_eq!(radius, CORNER);
    }
}
