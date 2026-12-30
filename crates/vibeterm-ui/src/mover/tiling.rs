use std::collections::HashMap;

use super::{NEAR, NEARLY_THERE, spring::Spring};
use crate::{COMES, PaneId, Rect, Side, TabId};

const DRIFTS: f32 = 10.0;
const GROWS_FROM: f32 = 0.08;
const AN_EDGE: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    Tab(TabId, usize),
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tiled {
    pub pane: PaneId,
    pub laid: Rect,
    pub to: Rect,
    pub is_lit: bool,
    pub is_together: bool,
    pub dim: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tiles {
    pub seen: Seen,
    pub panes: Vec<Tiled>,
    pub filler: Option<PaneId>,
    pub pulled: Option<PaneId>,
    pub has_cards: bool,
    pub is_held: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub shown: Rect,
    pub moved: (f32, f32),
    pub veil: f32,
    pub lit: f32,
    pub together: f32,
    pub dim: f32,
    pub is_over: bool,
    pub folds: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Going {
    Here,
    Away,
    Under,
}

#[derive(Clone, Copy, Debug)]
struct Placed {
    sides: [Spring; 4],
    laid: Rect,
    to: Rect,
    presence: Spring,
    lit: Spring,
    is_lit: bool,
    together: Spring,
    is_together: bool,
    dim: Spring,
    dims_to: f32,
    going: Going,
    hangs_by: Option<Side>,
}

#[derive(Clone, Copy, Debug)]
struct Drift {
    from: f32,
    fades: bool,
    presence: Spring,
}

#[derive(Debug, Default)]
pub struct Tiling {
    seen: Option<Seen>,
    filler: Option<PaneId>,
    pulled: Option<PaneId>,
    let_go_of: Option<PaneId>,
    placed: HashMap<PaneId, Placed>,
    drift: Option<Drift>,
    carded: Option<Spring>,
}

impl Seen {
    fn is_the_same_as(self, other: Self) -> bool {
        match (self, other) {
            (Self::Tab(one, _), Self::Tab(other, _)) => one == other,
            (one, other) => one == other,
        }
    }

    fn is_before(self, other: Self) -> bool {
        match (self, other) {
            (Self::Tab(_, one), Self::Tab(_, other)) => one < other,
            (Self::Tab(..), Self::Settings) => true,
            (Self::Settings, _) => false,
        }
    }

    fn is_a_tab(self) -> bool {
        matches!(self, Self::Tab(..))
    }
}

impl Placed {
    fn resting(at: Rect) -> Self {
        Self {
            sides: sides_of(at).map(Spring::resting),
            laid: at,
            to: at,
            presence: Spring::resting(1.0),
            lit: Spring::resting(0.0),
            is_lit: false,
            together: Spring::resting(0.0),
            is_together: false,
            dim: Spring::resting(0.0),
            dims_to: 0.0,
            going: Going::Here,
            hangs_by: None,
        }
    }

    fn from_its(side: Side, at: Rect) -> Self {
        Self {
            sides: sides_of(folded(at, side)).map(Spring::resting),
            hangs_by: Some(side),
            ..Self::resting(at)
        }
    }

    fn growing(at: Rect) -> Self {
        let away = at.width.min(at.height) * GROWS_FROM;

        Self {
            sides: sides_of(at.inset(away)).map(Spring::resting),
            presence: Spring::resting(0.0),
            ..Self::resting(at)
        }
    }

    fn go(&mut self, step: f32) -> bool {
        let to = sides_of(self.to);
        let mut is_moving = self.presence.go(1.0, step, COMES, NEARLY_THERE);

        is_moving |= self
            .lit
            .go(share_of(self.is_lit), step, COMES, NEARLY_THERE);
        is_moving |= self
            .together
            .go(share_of(self.is_together), step, COMES, NEARLY_THERE);
        is_moving |= self.dim.go(self.dims_to, step, COMES, NEARLY_THERE);

        for (side, to) in self.sides.iter_mut().zip(to) {
            is_moving |= side.go(to, step, COMES, NEAR);
        }

        if !is_moving && self.going == Going::Here {
            self.hangs_by = None;
        }

        is_moving
    }

    fn shown(&self) -> Rect {
        let [left, top, right, bottom] = self.sides.map(|side| side.at.round());

        Rect::new(left, top, (right - left).max(0.0), (bottom - top).max(0.0))
    }
}

impl Tiling {
    pub fn settle(&mut self, tiles: &Tiles, scale: f32, step: f32, snaps: bool) -> bool {
        let before = self.seen.replace(tiles.seen);
        let filler = std::mem::replace(&mut self.filler, tiles.filler);

        self.pulled = tiles.pulled;

        let is_another = before.is_none_or(|before| !before.is_the_same_as(tiles.seen));

        if snaps || is_another {
            self.placed = tiles
                .panes
                .iter()
                .map(
                    |Tiled {
                         pane,
                         laid,
                         to,
                         is_lit,
                         is_together,
                         dim,
                     }| {
                        let resting = Placed {
                            laid: *laid,
                            lit: Spring::resting(share_of(*is_lit)),
                            is_lit: *is_lit,
                            together: Spring::resting(share_of(*is_together)),
                            is_together: *is_together,
                            dim: Spring::resting(*dim),
                            dims_to: *dim,
                            ..Placed::resting(*to)
                        };

                        (*pane, resting)
                    },
                )
                .collect();
            self.drift = before.filter(|_| !snaps).map(|before| {
                let from = if before.is_before(tiles.seen) {
                    DRIFTS
                } else {
                    -DRIFTS
                };

                Drift {
                    from: from * scale,
                    fades: !(before.is_a_tab() && tiles.seen.is_a_tab()),
                    presence: Spring::resting(0.0),
                }
            });
            self.let_go_of = None;
            self.carded = None;
        } else {
            if filler != tiles.filler {
                self.let_go_of = filler;
            }

            self.aim(tiles, filler, AN_EDGE * scale);
        }

        let carded = share_of(tiles.has_cards);
        let mut is_moving = self.carded.get_or_insert(Spring::resting(carded)).go(
            carded,
            step,
            COMES,
            NEARLY_THERE,
        );

        if tiles.is_held {
            for placed in self.placed.values_mut() {
                placed.sides = sides_of(placed.to).map(Spring::resting);
            }
        }

        for placed in self.placed.values_mut() {
            is_moving |= placed.go(step);
        }

        if !is_moving {
            self.placed.retain(|_, placed| placed.going == Going::Here);
            self.let_go_of = None;
        }

        if let Some(drift) = &mut self.drift {
            if drift.presence.go(1.0, step, COMES, NEARLY_THERE) {
                is_moving = true;
            } else {
                self.drift = None;
            }
        }

        is_moving
    }

    fn aim(&mut self, tiles: &Tiles, filler_before: Option<PaneId>, near: f32) {
        let was: HashMap<PaneId, Rect> = self
            .placed
            .iter()
            .filter(|(_, placed)| placed.going == Going::Here)
            .map(|(pane, placed)| (*pane, placed.to))
            .collect();
        let stays: Vec<(Rect, Rect)> = tiles
            .panes
            .iter()
            .filter_map(|tiled| Some((*was.get(&tiled.pane)?, tiled.to)))
            .collect();

        for Tiled {
            pane,
            laid,
            to,
            is_lit,
            is_together,
            dim,
        } in &tiles.panes
        {
            let placed = self.placed.entry(*pane).or_insert_with(|| {
                if filler_before.is_some() {
                    return Placed::resting(*to);
                }

                stays
                    .iter()
                    .find_map(|(was, stays)| outer_side(*to, *was, *stays, near))
                    .map_or_else(|| Placed::growing(*to), |side| Placed::from_its(side, *to))
            });

            placed.laid = *laid;
            placed.to = *to;
            placed.is_lit = *is_lit;
            placed.is_together = *is_together;
            placed.dims_to = *dim;
            placed.going = Going::Here;
        }

        self.placed.retain(|pane, placed| {
            if placed.going != Going::Here || tiles.panes.iter().any(|here| here.pane == *pane) {
                return true;
            }

            placed.is_lit = false;
            placed.is_together = false;
            placed.dims_to = 0.0;

            if tiles.filler.is_some() {
                placed.going = Going::Under;
                return true;
            }

            let side = stays
                .iter()
                .find_map(|(was, now)| outer_side(placed.to, *now, *was, near));

            if let Some(side) = side {
                placed.going = Going::Away;
                placed.hangs_by = Some(side);
                placed.to = folded(placed.to, side);
            }

            side.is_some()
        });
    }

    pub fn carded(&self) -> f32 {
        self.carded.map_or(0.0, |carded| carded.at.clamp(0.0, 1.0))
    }

    pub fn tile_of(&self, pane: PaneId) -> Option<Tile> {
        let placed = self.placed.get(&pane)?;
        let shown = placed.shown();
        let laid = placed.laid;

        let mut moved = (shown.x - laid.x, shown.y - laid.y);

        if placed.hangs_by == Some(Side::Left) {
            moved.0 = shown.right() - laid.right();
        }

        if placed.hangs_by == Some(Side::Above) {
            moved.1 = shown.bottom() - laid.bottom();
        }

        let drifted = self.drifted();

        Some(Tile {
            shown,
            moved: (moved.0 + drifted.0, moved.1),
            veil: 1.0 - placed.presence.at.clamp(0.0, 1.0) * drifted.1,
            lit: placed.lit.at.clamp(0.0, 1.0),
            together: placed.together.at.clamp(0.0, 1.0),
            dim: placed.dim.at.clamp(0.0, 1.0),
            is_over: [self.filler, self.pulled, self.let_go_of].contains(&Some(pane)),
            folds: placed.going == Going::Away,
        })
    }

    fn drifted(&self) -> (f32, f32) {
        self.drift.map_or((0.0, 1.0), |drift| {
            let presence = drift.presence.at.clamp(0.0, 1.0);
            let seen = if drift.fades { presence } else { 1.0 };

            ((drift.from * (1.0 - presence)).round(), seen)
        })
    }
}

fn sides_of(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.right(), rect.bottom()]
}

fn folded(rect: Rect, side: Side) -> Rect {
    match side {
        Side::Left => Rect { width: 0.0, ..rect },
        Side::Above => Rect {
            height: 0.0,
            ..rect
        },

        Side::Right => Rect {
            x: rect.right(),
            width: 0.0,
            ..rect
        },

        Side::Below => Rect {
            y: rect.bottom(),
            height: 0.0,
            ..rect
        },
    }
}

fn share_of(is_so: bool) -> f32 {
    f32::from(u8::from(is_so))
}

fn outer_side(part: Rect, whole: Rect, left: Rect, near: f32) -> Option<Side> {
    let shared = part.shared_with(&whole);
    let is_the_edge = |part: f32, whole: f32, left: f32| {
        (part - whole).abs() <= near && (left - whole).abs() > near
    };

    if shared.width <= 0.0 || shared.height <= 0.0 {
        return None;
    }

    [
        (Side::Left, is_the_edge(part.x, whole.x, left.x)),
        (Side::Above, is_the_edge(part.y, whole.y, left.y)),
        (
            Side::Right,
            is_the_edge(part.right(), whole.right(), left.right()),
        ),
        (
            Side::Below,
            is_the_edge(part.bottom(), whole.bottom(), left.bottom()),
        ),
    ]
    .into_iter()
    .find(|(_, is_it)| *is_it)
    .map(|(side, _)| side)
}

#[cfg(test)]
mod tests {
    use super::{DRIFTS, Seen, Tile, Tiled, Tiles, Tiling};
    use crate::{PaneId, Rect, TabId};

    const STEP: f32 = 1.0 / 60.0;
    const WHOLE: Rect = Rect::new(0.0, 30.0, 1001.0, 600.0);
    const LEFT: Rect = Rect::new(0.0, 30.0, 500.0, 600.0);
    const RIGHT: Rect = Rect::new(501.0, 30.0, 500.0, 600.0);

    struct Watched {
        tiling: Tiling,
        tab: TabId,
    }

    impl Watched {
        fn at(panes: &[(PaneId, Rect)]) -> Self {
            let mut watched = Self {
                tiling: Tiling::default(),
                tab: TabId::another(),
            };

            assert!(!watched.go(panes, None));
            watched
        }

        fn go(&mut self, panes: &[(PaneId, Rect)], filler: Option<PaneId>) -> bool {
            self.see(Seen::Tab(self.tab, 0), panes, filler)
        }

        fn see(&mut self, seen: Seen, panes: &[(PaneId, Rect)], filler: Option<PaneId>) -> bool {
            let tiles = Tiles {
                seen,
                panes: panes
                    .iter()
                    .map(|(pane, rect)| Tiled {
                        pane: *pane,
                        laid: *rect,
                        to: *rect,
                        is_lit: false,
                        is_together: false,
                        dim: 0.0,
                    })
                    .collect(),
                filler,
                pulled: None,
                has_cards: panes.len() > 1,
                is_held: false,
            };

            self.tiling.settle(&tiles, 1.0, STEP, false)
        }

        fn rest(&mut self, panes: &[(PaneId, Rect)], filler: Option<PaneId>) {
            let frames = (0..120).take_while(|_| self.go(panes, filler)).count();

            assert!(frames < 60, "{frames}");
        }

        fn tile(&self, pane: PaneId) -> Tile {
            self.tiling.tile_of(pane).unwrap()
        }
    }

    #[test]
    fn a_new_pane_pushes_in_from_its_outer_edge_and_the_other_gives_way() {
        let [one, other] = [(); 2].map(|()| PaneId::another());
        let mut watched = Watched::at(&[(one, WHOLE)]);

        let both = [(one, LEFT), (other, RIGHT)];

        let mut last = f32::MAX;

        for _ in 0..8 {
            assert!(watched.go(&both, None));

            let (old, new) = (watched.tile(one).shown, watched.tile(other).shown);

            assert_eq!(new.right(), WHOLE.right());
            assert!(new.x < last && (new.x - old.right()).abs() <= 2.0);
            assert_eq!(watched.tile(other).moved.0, new.x - RIGHT.x);
            assert_eq!(watched.tile(one).moved, (0.0, 0.0));

            last = new.x;
        }

        watched.rest(&both, None);

        assert_eq!(watched.tile(one).shown, LEFT);
        assert_eq!(watched.tile(other).shown, RIGHT);
        assert_eq!(watched.tile(other).moved, (0.0, 0.0));
    }

    #[test]
    fn a_pane_put_at_the_left_comes_from_the_left() {
        let [one, other] = [(); 2].map(|()| PaneId::another());
        let mut watched = Watched::at(&[(one, WHOLE)]);

        watched.go(&[(other, LEFT), (one, RIGHT)], None);

        let (new, old) = (watched.tile(other), watched.tile(one));

        assert_eq!(new.shown.x, 0.0);
        assert!(new.moved.0 < -400.0);
        assert!((old.shown.x + old.moved.0 - RIGHT.x - 2.0 * old.moved.0).abs() < 1.0);
    }

    #[test]
    fn a_closed_pane_folds_away_and_is_then_forgotten() {
        let [one, other] = [(); 2].map(|()| PaneId::another());

        let mut watched = Watched::at(&[(one, LEFT), (other, RIGHT)]);

        watched.go(&[(one, WHOLE)], None);

        let going = watched.tile(other);

        assert_eq!(going.shown.right(), RIGHT.right());
        assert!(going.shown.width < RIGHT.width && going.shown.width > 0.0);

        watched.rest(&[(one, WHOLE)], None);

        assert_eq!(watched.tiling.tile_of(other), None);
        assert_eq!(watched.tile(one).shown, WHOLE);
    }

    #[test]
    fn a_pane_that_fills_the_tab_grows_over_the_others_and_goes_back() {
        let [one, other] = [(); 2].map(|()| PaneId::another());

        let both = [(one, LEFT), (other, RIGHT)];
        let mut watched = Watched::at(&both);

        watched.go(&[(other, WHOLE)], Some(other));

        assert_eq!(watched.tile(one).shown, LEFT);
        assert!(watched.tile(other).is_over && !watched.tile(one).is_over);
        assert!(watched.tile(other).shown.width > RIGHT.width);

        watched.rest(&[(other, WHOLE)], Some(other));

        assert_eq!(watched.tiling.tile_of(one), None);

        watched.go(&both, None);

        assert_eq!(watched.tile(one).shown, LEFT);
        assert!(watched.tile(other).is_over && watched.tile(other).shown.x < RIGHT.x);

        watched.rest(&both, None);

        assert!(!watched.tile(other).is_over);
    }

    #[test]
    fn another_tab_drifts_in_from_the_side_it_is_at() {
        let [one, other] = [(); 2].map(|()| PaneId::another());
        let mut watched = Watched::at(&[(one, WHOLE)]);

        let first = watched.tab;
        let second = TabId::another();

        assert!(watched.see(Seen::Tab(second, 1), &[(other, WHOLE)], None));

        let tile = watched.tile(other);

        assert!(tile.moved.0 > 0.0 && tile.moved.0 <= DRIFTS);
        assert_eq!(tile.veil, 0.0);
        assert_eq!(tile.shown, WHOLE);

        while watched.see(Seen::Tab(second, 1), &[(other, WHOLE)], None) {}

        assert_eq!(watched.tile(other).moved, (0.0, 0.0));
        assert_eq!(watched.tile(other).veil, 0.0);

        watched.see(Seen::Tab(first, 0), &[(one, WHOLE)], None);

        assert!(watched.tile(one).moved.0 < 0.0);
        assert_eq!(watched.tiling.tile_of(other), None);
    }

    #[test]
    fn a_tab_fades_in_only_where_the_settings_were() {
        let pane = PaneId::another();
        let mut watched = Watched::at(&[(pane, WHOLE)]);

        let tab = Seen::Tab(watched.tab, 0);

        watched.see(Seen::Settings, &[], None);
        watched.see(tab, &[(pane, WHOLE)], None);

        assert!(watched.tile(pane).veil > 0.5);
    }

    #[test]
    fn a_pane_shown_where_it_would_land_keeps_its_letters_in_place() {
        let [one, other] = [(); 2].map(|()| PaneId::another());
        let mut watched = Watched::at(&[(one, WHOLE)]);
        let tiles = |laid: Rect, more: Option<PaneId>| Tiles {
            seen: Seen::Tab(TabId::another(), 0),
            panes: [
                Some((one, laid, RIGHT)),
                more.map(|more| (more, LEFT, LEFT)),
            ]
            .into_iter()
            .flatten()
            .map(|(pane, laid, to)| Tiled {
                pane,
                laid,
                to,
                is_lit: false,
                is_together: false,
                dim: 0.0,
            })
            .collect(),
            filler: None,
            pulled: None,
            has_cards: true,
            is_held: false,
        };
        let seen = Seen::Tab(watched.tab, 0);

        let preview = Tiles {
            seen,
            ..tiles(WHOLE, None)
        };

        while watched.tiling.settle(&preview, 1.0, STEP, false) {}

        assert_eq!(watched.tile(one).shown, RIGHT);
        assert_eq!(watched.tile(one).moved.0, RIGHT.x);

        let landed = Tiles {
            seen,
            ..tiles(RIGHT, Some(other))
        };

        watched.tiling.settle(&landed, 1.0, STEP, false);

        assert_eq!(watched.tile(one).moved.0, 0.0);
        assert!(watched.tile(other).veil > 0.5);
        assert!(watched.tile(other).shown.width > LEFT.width * 0.7);
    }

    #[test]
    fn a_tab_split_becomes_cards_little_by_little_and_the_light_goes_with_the_keys() {
        let [one, other] = [(); 2].map(|()| PaneId::another());
        let mut watched = Watched::at(&[(one, WHOLE)]);

        let seen = Seen::Tab(watched.tab, 0);
        let tiles = |lit: PaneId| Tiles {
            seen,
            panes: [(one, LEFT), (other, RIGHT)]
                .map(|(pane, rect)| Tiled {
                    pane,
                    laid: rect,
                    to: rect,
                    is_lit: pane == lit,
                    is_together: false,
                    dim: 0.0,
                })
                .to_vec(),
            filler: None,
            pulled: None,
            has_cards: true,
            is_held: false,
        };

        assert_eq!(watched.tiling.carded(), 0.0);
        assert!(watched.tiling.settle(&tiles(other), 1.0, STEP, false));

        let carded = watched.tiling.carded();

        assert!(carded > 0.0 && carded < 1.0);

        while watched.tiling.settle(&tiles(other), 1.0, STEP, false) {}

        assert_eq!(watched.tiling.carded(), 1.0);
        assert_eq!((watched.tile(one).lit, watched.tile(other).lit), (0.0, 1.0));

        watched.tiling.settle(&tiles(one), 1.0, STEP, false);

        assert!(watched.tile(one).lit > 0.0 && watched.tile(other).lit < 1.0);

        watched.see(Seen::Tab(TabId::another(), 1), &[(other, WHOLE)], None);

        assert_eq!(watched.tiling.carded(), 0.0);
    }
}
