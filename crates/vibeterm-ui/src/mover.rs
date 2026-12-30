mod spring;
mod tiling;

use std::{
    collections::{HashMap, HashSet},
    mem::{self, Discriminant, discriminant},
    ops::Range,
    time::{Duration, Instant},
};

use spring::GOES;
pub use spring::{COMES, Spring};
use tiling::Tiling;
pub use tiling::{Seen, Tile, Tiled, Tiles};
use vibeterm_config::CursorMotion;
use vibeterm_core::Rgb;

use crate::{
    Along, Coming, Entrance, Glider, Icon, Moving, PaneId, Rect, Shape, Tint, Track, Working,
    progress::Meter,
};

const A_STEP_AROUND: Duration = Duration::from_millis(45);
const A_HOP: Duration = Duration::from_millis(1100);
const A_FRAME_OF_WORK: Duration = Duration::from_millis(16);
const LONGEST_STEP: f32 = 0.05;
const FIRST_STEP: f32 = 0.008;
const NEAR: f32 = 0.25;
const NEARLY_THERE: f32 = 0.004;
const LIGHTS_UP: f32 = 54.0;
const LEADS: f32 = 1.55;
const FOLLOWS: f32 = 0.8;
const DEEP: f32 = 1e5;
pub(crate) const FAINT_RING: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub size: (u32, u32),
    pub scale: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub now: Instant,
    pub is_still: bool,
    pub stand: Stand,
}

#[derive(Clone, Copy, Debug)]
struct Gliding {
    x: Spring,
    y: Spring,
    width: Spring,
    height: Spring,
    shown: Rect,
    is_seen: bool,
}

#[derive(Clone, Copy, Debug)]
struct Glowing {
    strength: Spring,
    tint: Tint,
    is_seen: bool,
}

#[derive(Clone, Copy, Debug, Default)]
struct Metered {
    meter: Meter,
    is_seen: bool,
}

#[derive(Clone, Debug)]
struct Group {
    x: Spring,
    y: Spring,
    presence: Spring,
    width: Option<Spring>,
    left: f32,
    waits: f32,
    from: (f32, f32),
    fades: bool,
    parent: Option<Entrance>,
    clip: Option<Rect>,
    moved: (f32, f32),
    drawn: Range<usize>,
}

#[derive(Clone, Debug)]
struct Leaving {
    who: Entrance,
    shapes: Vec<Shape>,
    presence: Spring,
    drawn_at: f32,
    from: (f32, f32),
    clip: Option<Rect>,
    width: Option<Spring>,
    left: f32,
    moved: (f32, f32),
}

#[derive(Clone, Copy, Debug)]
struct Level {
    who: Option<Entrance>,
    by: Offset,
    base: (f32, f32),
    start: usize,
    clip: Option<Rect>,
    outer: Option<Rect>,
}

#[derive(Clone, Copy, Debug)]
struct Offset {
    x: f32,
    y: f32,
    opacity: f32,
}

#[derive(Debug, Default)]
pub struct Mover {
    began: Option<Instant>,
    last: Option<Instant>,
    stand: Option<Stand>,
    step: f32,
    snaps: bool,
    tiling: Tiling,
    gliding: HashMap<Glider, Gliding>,
    glowing: HashMap<u64, Glowing>,
    metered: HashMap<u64, Metered>,
    groups: HashMap<Entrance, Group>,
    here: HashSet<Entrance>,
    leaving: Vec<Leaving>,
    hopping: Option<Spring>,
    clip: Option<Rect>,
    placed: Vec<Shape>,
    before: Vec<Shape>,
    wakes_at: Option<Instant>,
}

impl Offset {
    const NONE: Self = Self {
        x: 0.0,
        y: 0.0,
        opacity: 1.0,
    };

    fn rect(&self, rect: Rect) -> Rect {
        rect.moved(self.x, self.y)
    }

    fn tint(&self, tint: Tint) -> Tint {
        tint.faded(self.opacity)
    }

    fn apply(&self, shape: &mut Shape) {
        match shape {
            Shape::Fill { rect, tint, .. }
            | Shape::Border { rect, tint, .. }
            | Shape::Shadow { rect, tint, .. }
            | Shape::Icon { rect, tint, .. } => {
                *rect = self.rect(*rect);
                *tint = self.tint(*tint);
            }

            Shape::Text { x, y, tint, .. } => {
                *x += self.x;
                *y += self.y;
                *tint = self.tint(*tint);
            }

            Shape::Named { rect, tint, .. } => {
                *rect = self.rect(*rect);
                *tint = self.tint(*tint);
            }

            Shape::Specimen { rect, opacity, .. } => {
                *rect = self.rect(*rect);
                *opacity *= self.opacity;
            }

            Shape::ClipTo(rect) => *rect = rect.map(|rect| self.rect(rect)),
            Shape::Moving(_) => {}
        }
    }

    fn applied(&self, shape: &Shape) -> Shape {
        let mut shape = shape.clone();

        self.apply(&mut shape);
        shape
    }
}

impl Gliding {
    fn resting(at: Rect) -> Self {
        Self {
            x: Spring::resting(at.x),
            y: Spring::resting(at.y),
            width: Spring::resting(at.width),
            height: Spring::resting(at.height),
            shown: at,
            is_seen: true,
        }
    }
}

impl Mover {
    pub fn placed(&self) -> &[Shape] {
        &self.placed
    }

    pub fn tile_of(&self, pane: PaneId) -> Option<Tile> {
        self.tiling.tile_of(pane)
    }

    pub fn carded(&self) -> f32 {
        self.tiling.carded()
    }

    pub fn begin(&mut self, tiles: &Tiles, moment: Moment) {
        let now = moment.now;
        let is_first = self.began.is_none();

        self.began.get_or_insert(now);
        self.step = self.last.take().map_or(FIRST_STEP, |last| {
            now.saturating_duration_since(last)
                .as_secs_f32()
                .min(LONGEST_STEP)
        });
        self.snaps =
            moment.is_still || is_first || self.stand.is_some_and(|stand| stand != moment.stand);
        self.stand = Some(moment.stand);
        self.wakes_at = None;

        if self
            .tiling
            .settle(tiles, moment.stand.scale, self.step, self.snaps)
        {
            self.goes_on(now);
        }
    }

    pub fn place<'a>(
        &mut self,
        shapes: impl Iterator<Item = &'a Shape> + Clone,
        moment: Moment,
    ) -> Option<Instant> {
        let now = moment.now;
        let began = *self.began.get_or_insert(now);

        mem::swap(&mut self.placed, &mut self.before);
        self.placed.clear();
        self.clip = None;
        self.gliding
            .values_mut()
            .for_each(|gliding| gliding.is_seen = false);
        self.glowing
            .values_mut()
            .for_each(|glowing| glowing.is_seen = false);
        self.metered
            .values_mut()
            .for_each(|metered| metered.is_seen = false);
        self.part_with_those_gone(shapes.clone());

        let mut level = Level {
            who: None,
            by: Offset::NONE,
            base: (0.0, 0.0),
            start: 0,
            clip: None,
            outer: None,
        };
        let mut around = Vec::new();

        for shape in shapes {
            match shape {
                Shape::Moving(Moving::Enter(coming)) => {
                    self.let_leave(Some(discriminant(&coming.who)), now);

                    let inner = self.entered(coming, &level, now);

                    around.push(mem::replace(&mut level, inner));
                }

                Shape::Moving(Moving::Entered) => {
                    if let Some(group) = level.who.and_then(|who| self.groups.get_mut(&who)) {
                        group.drawn = level.start..self.placed.len();
                    }

                    if let Some(outer) = around.pop() {
                        if level.clip != outer.clip {
                            self.clip = level.outer;
                            self.placed.push(Shape::ClipTo(level.outer));
                        }

                        level = outer;
                    }
                }

                Shape::Moving(Moving::ClipTo(who)) => {
                    let shown = self.gliding.get(who).map(|gliding| gliding.shown);

                    level.clip = narrowed(level.clip, shown);
                    self.clip_to(self.clip, level.clip);
                }

                Shape::Moving(moving) => self.moved(moving, &level, began, &moment),

                Shape::ClipTo(rect) => {
                    self.clip_to(rect.map(|rect| level.by.rect(rect)), level.clip);
                }

                shape => self.placed.push(level.by.applied(shape)),
            }
        }

        self.let_leave(None, now);
        self.gliding.retain(|_, gliding| gliding.is_seen);
        self.glowing.retain(|_, glowing| glowing.is_seen);
        self.metered.retain(|_, metered| metered.is_seen);
        self.last = (self.wakes_at == Some(now)).then_some(now);
        self.wakes_at
    }

    fn part_with_those_gone<'a>(&mut self, shapes: impl Iterator<Item = &'a Shape>) {
        self.here.clear();
        self.here.extend(shapes.filter_map(|shape| match shape {
            Shape::Moving(Moving::Enter(coming)) => Some(coming.who),
            _ => None,
        }));

        if self.snaps {
            self.leaving.clear();
            self.groups.retain(|who, _| self.here.contains(who));
            return;
        }

        let Self {
            groups,
            here,
            leaving,
            before,
            tiling,
            ..
        } = self;

        let gone: Vec<(Entrance, Group)> =
            groups.extract_if(|who, _| !here.contains(who)).collect();

        for (who, group) in &gone {
            let goes_with_another = group
                .parent
                .is_some_and(|parent| gone.iter().any(|(who, _)| *who == parent));

            if !group.fades || goes_with_another || group.presence.at <= NEARLY_THERE {
                continue;
            }

            if let Some(pane) = pane_of(*who)
                && !tiling.tile_of(pane).is_some_and(|tile| tile.folds)
            {
                continue;
            }

            leaving.push(Leaving {
                who: *who,
                shapes: before.get(group.drawn.clone()).unwrap_or_default().to_vec(),
                presence: group.presence,
                drawn_at: group.presence.at,
                from: group.from,
                clip: group.clip,
                width: group.width,
                left: group.left,
                moved: group.moved,
            });
        }
    }

    fn let_leave(&mut self, kind: Option<Discriminant<Entrance>>, now: Instant) {
        if self.leaving.is_empty() {
            return;
        }

        let clip = self.clip;
        let step = self.step;
        let mut left = mem::take(&mut self.leaving);

        left.retain_mut(|leaving| {
            if kind.is_some_and(|kind| kind != discriminant(&leaving.who)) {
                return true;
            }

            if self.here.contains(&leaving.who) {
                return true;
            }

            let mut clip = leaving.clip;
            let mut by = Offset::NONE;

            if let Some(pane) = pane_of(leaving.who) {
                let Some(tile) = self.tiling.tile_of(pane) else {
                    return false;
                };

                clip = narrowed(clip, Some(tile.shown));
                by.x = tile.moved.0 - leaving.moved.0;
                by.y = tile.moved.1 - leaving.moved.1;
            } else {
                let quickness = if leaving.width.is_some() { COMES } else { GOES };
                let is_fading = leaving.presence.go(0.0, step, quickness, NEARLY_THERE);
                let is_folding = leaving
                    .width
                    .as_mut()
                    .is_some_and(|width| width.go(0.0, step, COMES, NEAR));

                if !is_fading && !is_folding {
                    return false;
                }

                let presence = leaving.presence.at.min(leaving.drawn_at);
                let moved = leaving.drawn_at - presence;

                by = Offset {
                    x: (leaving.from.0 * moved).round(),
                    y: (leaving.from.1 * moved).round(),
                    opacity: presence / leaving.drawn_at,
                };

                if let Some(width) = leaving.width {
                    clip = narrowed(clip, Some(column(leaving.left, width.at)));
                }
            }

            self.placed.push(Shape::ClipTo(clip));

            for shape in &leaving.shapes {
                self.placed.push(match by.applied(shape) {
                    Shape::ClipTo(rect) => Shape::ClipTo(narrowed(rect, clip)),
                    shape => shape,
                });
            }

            self.goes_on(now);
            true
        });

        self.placed.push(Shape::ClipTo(clip));
        self.leaving = left;
    }

    fn clip_to(&mut self, rect: Option<Rect>, within: Option<Rect>) {
        self.clip = narrowed(rect, within);
        self.placed.push(Shape::ClipTo(self.clip));
    }

    fn goes_on(&mut self, now: Instant) {
        self.wake_at(now);
    }

    fn wake_at(&mut self, at: Instant) {
        self.wakes_at = Some(self.wakes_at.map_or(at, |sooner| sooner.min(at)));
    }

    fn entered(&mut self, coming: &Coming, level: &Level, now: Instant) -> Level {
        let Coming {
            who,
            from,
            at,
            width,
            waits,
            reach,
            fades,
            is_held,
            is_there,
        } = *coming;
        let come_back = self
            .leaving
            .iter()
            .position(|leaving| leaving.who == who)
            .map(|place| {
                let leaving = self.leaving.swap_remove(place);

                (leaving.presence, leaving.width)
            });

        let group = self.groups.entry(who).or_insert_with(|| Group {
            x: Spring::resting(at.0),
            y: Spring::resting(at.1),
            presence: come_back.map_or(
                Spring::resting(f32::from(u8::from(is_there))),
                |(presence, _)| presence,
            ),
            width: width.map(|_| {
                come_back
                    .and_then(|(_, width)| width)
                    .unwrap_or(Spring::resting(0.0))
            }),
            left: 0.0,
            waits,
            moved: (0.0, 0.0),
            from,
            fades,
            parent: None,
            clip: None,
            drawn: 0..0,
        });

        group.from = from;
        group.fades = fades;
        group.parent = level.who;
        group.clip = self.clip;

        let step = self.step;
        let mut is_moving = false;

        if self.snaps || is_held {
            group.x = Spring::resting(at.0);
            group.y = Spring::resting(at.1);
        } else {
            for (spring, to) in [(&mut group.x, at.0), (&mut group.y, at.1)] {
                spring.is_no_farther_than(reach, to);
                is_moving |= spring.go(to, step, COMES, NEAR);
            }
        }

        if self.snaps {
            group.presence = Spring::resting(1.0);
        } else {
            group.waits -= step;

            if group.waits > 0.0 {
                is_moving = true;
            } else {
                is_moving |= group.presence.go(1.0, step, COMES, NEARLY_THERE);
            }
        }

        if let Some((spring, width)) = group.width.as_mut().zip(width) {
            if self.snaps || is_held {
                *spring = Spring::resting(width);
            } else {
                is_moving |= spring.go(width, step, COMES, NEAR);
            }
        }

        let mut presence = group.presence.at.clamp(0.0, 1.0);

        let mut x = group.x.at - at.0 + from.0 * (1.0 - presence);
        let mut y = group.y.at - at.1 + from.1 * (1.0 - presence);
        let mut within = None;

        if let Some(width) = group.width {
            group.left = level.by.x + at.0 + x.round();
            within = Some(column(group.left, width.at));
        }

        if let Some(pane) = pane_of(who)
            && let Some(tile) = self.tiling.tile_of(pane)
        {
            (x, y) = tile.moved;
            presence *= 1.0 - tile.veil;
            within = Some(tile.shown);
            group.moved = tile.moved;
        }

        let outer = self.clip;

        if is_moving {
            self.goes_on(now);
        }

        if within.is_some() {
            self.clip_to(outer, within);
        }

        Level {
            who: Some(who),
            by: Offset {
                x: level.by.x + x.round(),
                y: level.by.y + y.round(),
                opacity: level.by.opacity * presence,
            },
            base: (level.base.0 + at.0, level.base.1 + at.1),
            start: self.placed.len(),
            clip: narrowed(level.clip, within),
            outer,
        }
    }

    fn moved(&mut self, moving: &Moving, level: &Level, began: Instant, moment: &Moment) {
        let now = moment.now;
        let is_still = moment.is_still;
        let by = level.by;

        match moving {
            Moving::Gliding {
                who,
                along,
                rect,
                tint,
                radius,
                is_held,
            } => {
                let shown = self.glided(*who, *along, *rect, *is_held, level, now);

                self.placed.push(Shape::Fill {
                    rect: shown,
                    tint: by.tint(*tint),
                    radius: *radius,
                });
            }

            Moving::Joined {
                who,
                rect,
                tint,
                behind,
                radius,
                foot,
                is_held,
            } => {
                let shown = self.stretched(*who, *rect, *is_held, level, now);

                self.join_to_what_is_below(
                    shown,
                    by.tint(*tint),
                    by.tint(Tint::solid(*behind)),
                    *radius,
                    *foot,
                );
            }

            Moving::Ring {
                who,
                rect,
                tint,
                radius,
                width,
            } => {
                let shown = self.glided(*who, Along::Both, *rect, false, level, now);

                self.placed.push(Shape::Border {
                    rect: shown,
                    tint: by.tint(*tint),
                    radius: *radius,
                    width: *width,
                });
            }

            Moving::Glow {
                who,
                rect,
                tint,
                radius,
                is_on,
            } => {
                if let Some(tint) = self.glowed(*who, *tint, *is_on, now) {
                    self.placed.push(Shape::Fill {
                        rect: by.rect(*rect),
                        tint: by.tint(tint),
                        radius: *radius,
                    });
                }
            }

            Moving::Card {
                who,
                rect,
                tint,
                edge,
                radius,
                width,
                reach,
            } => {
                let rect = self.glided(*who, Along::Down, *rect, false, level, now);
                let shade = Tint::solid(Rgb::new(0, 0, 0)).faded(0.4);

                self.placed.extend([
                    Shape::Shadow {
                        rect,
                        reach: *reach,
                        tint: by.tint(shade),
                    },
                    Shape::Fill {
                        rect,
                        tint: by.tint(*tint),
                        radius: *radius,
                    },
                    Shape::Border {
                        rect,
                        tint: by.tint(Tint::solid(*edge)),
                        radius: *radius,
                        width: *width,
                    },
                ]);
            }

            Moving::Orbit { rect, tint, behind } => {
                const STEPS: u8 = 24;
                const LENGTH: u8 = 14;

                let step = self.step_of(began, now, A_STEP_AROUND, is_still);
                let from = (step % usize::from(STEPS)) as u8 * (Icon::PARTS_OF_A_RING / STEPS);

                for (icon, opacity) in [
                    (Icon::RING, FAINT_RING),
                    (
                        Icon::Arc {
                            from,
                            length: LENGTH,
                        },
                        1.0,
                    ),
                ] {
                    self.placed.push(Shape::Icon {
                        rect: by.rect(*rect),
                        icon,
                        tint: by.tint(*tint).faded(opacity),
                        behind: *behind,
                    });
                }
            }

            Moving::Work {
                who,
                track,
                working,
                tint,
            } => {
                let shapes = self.worked(*who, track, *working, *tint, now, is_still);

                self.placed
                    .extend(shapes.iter().flatten().map(|shape| by.applied(shape)));
            }

            Moving::Hop {
                stops,
                tint,
                motion,
                speed,
            } => {
                let step = self.step_of(began, now, A_HOP, is_still);

                if let Some(to) = stops.get(step % stops.len().max(1)) {
                    let rect = by.rect(self.hopped(*to, *motion, speed.factor(), now));

                    self.placed.push(Shape::Fill {
                        rect,
                        tint: by.tint(*tint),
                        radius: 0.0,
                    });
                }
            }

            Moving::Enter(_) | Moving::Entered | Moving::ClipTo(_) => {}
        }
    }

    fn join_to_what_is_below(
        &mut self,
        rect: Rect,
        tint: Tint,
        behind: Tint,
        radius: f32,
        reach: f32,
    ) {
        let foot = Rect {
            y: rect.bottom() - reach,
            width: reach,
            height: reach,
            ..rect
        };
        let rounded = Rect {
            y: rect.bottom() - 2.0 * reach,
            width: 2.0 * reach,
            height: 2.0 * reach,
            ..rect
        };
        let feet = [
            (rect.x - reach, rect.x - 2.0 * reach),
            (rect.right(), rect.right()),
        ];

        for (foot_at, rounded_at) in feet {
            self.placed.push(Shape::Fill {
                rect: Rect { x: foot_at, ..foot },
                tint,
                radius: 0.0,
            });
            self.placed.push(Shape::Fill {
                rect: Rect {
                    x: rounded_at,
                    ..rounded
                },
                tint: behind,
                radius: reach,
            });
        }

        self.placed.push(Shape::Fill {
            rect: Rect {
                height: rect.height + radius,
                ..rect
            },
            tint,
            radius,
        });
    }

    fn step_of(&mut self, began: Instant, now: Instant, each: Duration, is_still: bool) -> usize {
        if is_still {
            return 0;
        }

        let step = (now - began).as_millis() / each.as_millis();

        self.wake_at(began + each * (step as u32 + 1));
        step as usize
    }

    fn glided(
        &mut self,
        who: Glider,
        along: Along,
        to: Rect,
        is_held: bool,
        level: &Level,
        now: Instant,
    ) -> Rect {
        let own = to.moved(-level.base.0, -level.base.1);
        let step = self.step;
        let settles = self.snaps || is_held;
        let gliding = self
            .gliding
            .entry(who)
            .or_insert_with(|| Gliding::resting(own));

        gliding.is_seen = true;

        let is_moving = if settles {
            *gliding = Gliding::resting(own);
            false
        } else {
            let Gliding {
                x,
                y,
                width,
                height,
                ..
            } = gliding;

            if along == Along::Across {
                *y = Spring::resting(own.y);
                *height = Spring::resting(own.height);
            } else if along == Along::Down {
                *x = Spring::resting(own.x);
                *width = Spring::resting(own.width);
            }

            [
                x.go(own.x, step, COMES, NEAR),
                y.go(own.y, step, COMES, NEAR),
                width.go(own.width, step, COMES, NEAR),
                height.go(own.height, step, COMES, NEAR),
            ]
            .contains(&true)
        };

        let at = Rect::new(
            gliding.x.at,
            gliding.y.at,
            gliding.width.at,
            gliding.height.at,
        );
        let there = at.moved(level.base.0 + level.by.x, level.base.1 + level.by.y);
        let shown = if is_moving { rounded(there) } else { there };

        gliding.shown = shown;

        if is_moving {
            self.goes_on(now);
        }

        shown
    }

    fn stretched(
        &mut self,
        who: Glider,
        to: Rect,
        is_held: bool,
        level: &Level,
        now: Instant,
    ) -> Rect {
        let to = to.moved(level.by.x, level.by.y);
        let step = self.step;
        let edges = |at: Rect| Gliding {
            width: Spring::resting(at.right()),
            ..Gliding::resting(at)
        };

        let gliding = self.gliding.entry(who).or_insert_with(|| edges(to));

        gliding.is_seen = true;

        if self.snaps || is_held {
            *gliding = edges(to);
            return to;
        }

        let goes_right = to.x + to.right() > gliding.x.at + gliding.width.at;
        let (left, right) = if goes_right {
            (FOLLOWS, LEADS)
        } else {
            (LEADS, FOLLOWS)
        };

        let is_moving = [
            gliding.x.go(to.x, step, COMES * left, NEAR),
            gliding.width.go(to.right(), step, COMES * right, NEAR),
        ]
        .contains(&true);

        gliding.shown = Rect {
            x: gliding.x.at,
            width: (gliding.width.at - gliding.x.at).max(0.0),
            ..to
        };

        let shown = gliding.shown;

        if is_moving {
            self.goes_on(now);
            rounded(shown)
        } else {
            shown
        }
    }

    fn glowed(&mut self, who: u64, tint: Tint, is_on: bool, now: Instant) -> Option<Tint> {
        if !is_on && !self.glowing.contains_key(&who) {
            return None;
        }

        let step = self.step;
        let to = f32::from(u8::from(is_on));
        let glowing = self.glowing.entry(who).or_insert(Glowing {
            strength: Spring::resting(0.0),
            tint,
            is_seen: true,
        });

        if is_on {
            glowing.tint = tint;
        }

        let is_moving = if self.snaps {
            glowing.strength = Spring::resting(to);
            false
        } else {
            let quickness = if is_on { LIGHTS_UP } else { GOES };

            glowing.strength.go(to, step, quickness, NEARLY_THERE)
        };
        let strength = glowing.strength.at.clamp(0.0, 1.0);
        let shown = glowing.tint.faded(strength);

        glowing.is_seen = is_on || is_moving;

        if is_moving {
            self.goes_on(now);
        }

        (strength > 0.0).then_some(shown)
    }

    fn worked(
        &mut self,
        who: u64,
        track: &Track,
        working: Working,
        tint: Tint,
        now: Instant,
        is_still: bool,
    ) -> Option<[Shape; 2]> {
        let is_there = working != Working::Not;

        if !is_there && !self.metered.contains_key(&who) {
            return None;
        }

        let Metered { meter, is_seen } = self.metered.entry(who).or_default();

        let is_moving = meter.go_on(working, tint, now, is_still);
        let shapes = meter.drawn(track, now, is_still);

        *is_seen = is_there || is_moving;

        if is_moving && working == Working::Going {
            self.wake_at(now + A_FRAME_OF_WORK);
        } else if is_moving {
            self.goes_on(now);
        }

        shapes
    }

    fn hopped(&mut self, to: Rect, motion: CursorMotion, speed: f32, now: Instant) -> Rect {
        let step = self.step;
        let hopping = self.hopping.get_or_insert(Spring::resting(to.x));

        if self.snaps || motion == CursorMotion::None {
            *hopping = Spring::resting(to.x);
            return to;
        }

        let is_moving = hopping.go(to.x, step, COMES * speed, NEAR);
        let left = hopping.at;

        if is_moving {
            self.goes_on(now);
        }

        match motion {
            CursorMotion::Trail => Rect {
                x: left.min(to.x).round(),
                width: (to.width + (left - to.x).abs()).round(),
                ..to
            },
            _ => Rect {
                x: left.round(),
                ..to
            },
        }
    }
}

fn rounded(rect: Rect) -> Rect {
    let x = rect.x.round();
    let y = rect.y.round();

    Rect::new(
        x,
        y,
        (rect.right().round() - x).max(0.0),
        (rect.bottom().round() - y).max(0.0),
    )
}

const fn pane_of(who: Entrance) -> Option<PaneId> {
    match who {
        Entrance::Pane(pane) | Entrance::PaneEdge(pane) => Some(pane),
        _ => None,
    }
}

fn column(left: f32, width: f32) -> Rect {
    Rect::new(left, -DEEP, width.round().max(0.0), 2.0 * DEEP)
}

fn narrowed(rect: Option<Rect>, outer: Option<Rect>) -> Option<Rect> {
    match (rect, outer) {
        (Some(rect), Some(outer)) => Some(rect.shared_with(&outer)),
        (rect, outer) => rect.or(outer),
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use vibeterm_core::Rgb;

    use super::{Moment, Mover, Seen, Stand, Tiles};
    use crate::{
        Along, Coming, Entrance, Glider, Measure, Moving, Rect, Shape, Tint, Track, Working,
    };

    const FRAME: Duration = Duration::from_millis(16);
    const TINT: Tint = Tint::solid(Rgb::new(200, 0, 90));
    const STAND: Stand = Stand {
        size: (800, 600),
        scale: 1.0,
    };

    struct Watched {
        mover: Mover,
        began: Instant,
        is_still: bool,
        stand: Stand,
    }

    impl Watched {
        fn new() -> Self {
            let mut watched = Self {
                mover: Mover::default(),
                began: Instant::now(),
                is_still: false,
                stand: STAND,
            };

            watched.at(0, &[]);
            watched
        }

        fn at(&mut self, frame: u32, shapes: &[Shape]) -> (Vec<(Rect, f32)>, bool) {
            let moment = Moment {
                now: self.began + frame * FRAME,
                is_still: self.is_still,
                stand: self.stand,
            };
            let tiles = Tiles {
                seen: Seen::Settings,
                panes: Vec::new(),
                filler: None,
                pulled: None,
                has_cards: false,
                is_held: false,
            };

            self.mover.begin(&tiles, moment);

            let wakes = self.mover.place(shapes.iter(), moment);
            let fills = self
                .mover
                .placed()
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Fill { rect, tint, .. } => Some((*rect, tint.opacity)),

                    _ => None,
                })
                .collect();

            (fills, wakes.is_some())
        }
    }

    fn lens(x: f32) -> Shape {
        Shape::Moving(Moving::Gliding {
            who: Glider::Lens,
            along: Along::Across,
            rect: Rect::new(x, 5.0, 100.0, 26.0),
            tint: TINT,
            radius: 7.0,
            is_held: false,
        })
    }

    fn fill(x: f32, y: f32) -> Shape {
        Shape::Fill {
            rect: Rect::new(x, y, 10.0, 10.0),
            tint: TINT,
            radius: 0.0,
        }
    }

    fn within(coming: Coming, shapes: Vec<Shape>) -> Vec<Shape> {
        let mut all = vec![Shape::Moving(Moving::Enter(coming))];

        all.extend(shapes);
        all.push(Shape::Moving(Moving::Entered));
        all
    }

    #[test]
    fn what_glides_starts_where_it_is_goes_on_its_way_and_rests_there() {
        let mut watched = Watched::new();

        let (first, moves) = watched.at(1, &[lens(10.0)]);

        assert_eq!((first[0].0.x, moves), (10.0, false));

        let (on_its_way, moves) = watched.at(2, &[lens(300.0)]);

        assert!(on_its_way[0].0.x > 10.0 && on_its_way[0].0.x < 300.0);
        assert!(moves);

        let (last, moves) = (3..60)
            .map(|frame| watched.at(frame, &[lens(300.0)]))
            .last()
            .unwrap();

        assert_eq!((last[0].0.x, moves), (300.0, false));
    }

    #[test]
    fn nothing_moves_and_nothing_wakes_where_no_motion_is_wanted() {
        let mut watched = Watched::new();
        let around = Rect::new(0.0, 0.0, 14.0, 14.0);

        watched.is_still = true;

        let shapes = |x: f32| {
            let mut shapes = within(Coming::from(Entrance::Settings, (90.0, 0.0)), vec![lens(x)]);

            shapes.extend([
                Shape::Moving(Moving::Orbit {
                    rect: around,
                    tint: TINT,
                    behind: Rgb::new(0, 0, 0),
                }),
                Shape::Moving(Moving::Glow {
                    who: 1,
                    rect: around,
                    tint: TINT,
                    radius: 0.0,
                    is_on: x > 100.0,
                }),
            ]);
            shapes
        };

        watched.at(1, &shapes(10.0));

        let (fills, moves) = watched.at(2, &shapes(300.0));

        assert_eq!(fills[0], (Rect::new(300.0, 5.0, 100.0, 26.0), 1.0));
        assert_eq!(fills.len(), 2);
        assert!(!moves);

        let (fills, moves) = watched.at(3, &[]);

        assert!(fills.is_empty() && !moves);
    }

    #[test]
    fn work_told_is_filled_in_and_wakes_nothing_once_it_is_or_where_there_is_none() {
        let mut watched = Watched::new();
        let work = |who: u64, working: Working| {
            Shape::Moving(Moving::Work {
                who,
                track: Track::over_a_pane(
                    Rect::new(0.0, 0.0, 120.0, 40.0),
                    10.0,
                    false,
                    &Measure::like(1.0, 8.0, 17.0),
                ),
                working,
                tint: TINT,
            })
        };

        assert_eq!(watched.at(1, &[work(1, Working::Not)]), (Vec::new(), false));

        let told = [work(1, Working::Somewhat(50)), work(2, Working::Failed)];

        assert!(watched.at(2, &told).1);

        let (filled, moves) = (3..100)
            .map(|frame| watched.at(frame, &told))
            .last()
            .unwrap();
        let widths: Vec<f32> = filled.iter().map(|(rect, _)| rect.width).collect();

        assert_eq!((widths, moves), (vec![100.0, 50.0, 100.0, 100.0], false));

        let over = [work(1, Working::Not), work(2, Working::Not)];

        assert!(watched.at(100, &over).1);
        assert_eq!(
            (101..200).map(|frame| watched.at(frame, &over)).last(),
            Some((Vec::new(), false))
        );
    }

    #[test]
    fn what_enters_comes_from_its_side_and_leaves_the_same_way() {
        let mut watched = Watched::new();
        let entering = within(
            Coming::from(Entrance::Message, (0.0, 40.0)),
            vec![fill(0.0, 100.0)],
        );

        let (first, _) = watched.at(1, &entering);

        assert!(first[0].0.y > 130.0 && first[0].1 < 0.2);

        let (later, moves) = (2..60)
            .map(|frame| watched.at(frame, &entering))
            .last()
            .unwrap();

        assert_eq!(
            (later[0], moves),
            ((Rect::new(0.0, 100.0, 10.0, 10.0), 1.0), false)
        );

        let (going, moves) = watched.at(61, &[]);

        assert!(going[0].1 < 1.0 && going[0].1 > 0.0 && moves);

        let (gone, moves) = (62..90).map(|frame| watched.at(frame, &[])).last().unwrap();

        assert!(gone.is_empty() && !moves);
    }

    #[test]
    fn what_comes_back_while_it_leaves_goes_on_from_where_it_is() {
        let mut watched = Watched::new();
        let entering = within(
            Coming::from(Entrance::Message, (0.0, 40.0)),
            vec![fill(0.0, 100.0)],
        );

        for frame in 1..60 {
            watched.at(frame, &entering);
        }

        let (going, _) = watched.at(60, &[]);
        let (back, _) = watched.at(61, &entering);

        assert_eq!(back.len(), 1);
        assert!((back[0].1 - going[0].1).abs() < 0.4);
        assert!(back[0].1 > 0.4);
    }

    #[test]
    fn what_is_carried_glides_and_what_is_held_is_where_the_hand_is() {
        let mut watched = Watched::new();
        let tab = |x: f32, is_held: bool| {
            within(
                Coming {
                    is_held,
                    ..Coming::from(Entrance::Palette, (0.0, 0.0)).at((x, 0.0))
                },
                vec![fill(x + 5.0, 0.0)],
            )
        };

        for frame in 1..40 {
            watched.at(frame, &tab(0.0, false));
        }

        let (gliding, _) = watched.at(41, &tab(200.0, false));

        assert!(gliding[0].0.x > 5.0 && gliding[0].0.x < 205.0);

        let (held, _) = watched.at(42, &tab(90.0, true));

        assert_eq!(held[0].0.x, 95.0);
    }

    #[test]
    fn what_glides_in_what_is_scrolled_does_not_lag_behind_it() {
        let mut watched = Watched::new();
        let scrolled = |by: f32| {
            within(
                Coming::from(Entrance::Palette, (0.0, 0.0)).at((-by, 0.0)),
                vec![lens(500.0 - by), fill(500.0 - by, 0.0)],
            )
        };

        for frame in 1..40 {
            watched.at(frame, &scrolled(0.0));
        }

        for frame in 41..50 {
            let (fills, _) = watched.at(frame, &scrolled(300.0));

            assert!((fills[0].0.x - fills[1].0.x).abs() <= 1.0, "{fills:?}");
        }
    }

    #[test]
    fn what_is_there_already_is_whole_from_its_first_frame() {
        let mut watched = Watched::new();
        let row = |is_there: bool| {
            within(
                Coming {
                    is_there,
                    ..Coming::from(Entrance::Row(4), (0.0, -6.0))
                },
                vec![fill(0.0, 32.0)],
            )
        };

        let (whole, moves) = watched.at(1, &row(true));

        assert_eq!((whole[0].0.y, whole[0].1, moves), (32.0, 1.0, false));

        let mut watched = Watched::new();

        let (coming, moves) = watched.at(1, &row(false));

        assert!(coming[0].1 < 1.0 && moves);
    }

    #[test]
    fn a_window_that_changes_its_size_is_followed_at_once() {
        let mut watched = Watched::new();

        for frame in 1..5 {
            watched.at(frame, &[lens(10.0)]);
        }

        watched.stand.size.0 += 40;

        let (fills, moves) = watched.at(6, &[lens(50.0)]);

        assert_eq!((fills[0].0.x, moves), (50.0, false));
    }

    #[test]
    fn a_glow_fades_in_and_out_and_then_nothing_is_kept_of_it() {
        let mut watched = Watched::new();
        let glow = |is_on: bool| {
            [Shape::Moving(Moving::Glow {
                who: 7,
                rect: Rect::new(0.0, 0.0, 10.0, 10.0),
                tint: TINT,
                radius: 0.0,
                is_on,
            })]
        };

        assert!(watched.at(1, &glow(false)).0.is_empty());

        let (first, moves) = watched.at(2, &glow(true));

        assert!(first[0].1 < 1.0 && moves);

        for frame in 3..60 {
            watched.at(frame, &glow(true));
        }

        let (going, _) = watched.at(60, &glow(false));

        assert!(going[0].1 > 0.0 && going[0].1 < 1.0);

        for frame in 61..120 {
            watched.at(frame, &glow(false));
        }

        assert!(watched.mover.glowing.is_empty());
    }
}
