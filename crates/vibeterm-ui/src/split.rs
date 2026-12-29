use crate::{Measure, PaneId, Rect};

const LEAST_SHARE: f32 = 0.1;
const DEEPEST_EDGE: f32 = 140.0;
const EDGE: f32 = 0.28;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Above,
    Below,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Landing {
    Beside(PaneId, Side),
    InPlaceOf(PaneId),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Split {
    One(PaneId),
    Two {
        is_across: bool,
        share: f32,
        both: Box<[Split; 2]>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum SplitShape<T> {
    One(T),
    Two {
        is_across: bool,
        share: f32,
        both: Box<[SplitShape<T>; 2]>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Divider {
    pub place: usize,
    pub is_across: bool,
    pub rect: Rect,
    pub within: Rect,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parted {
    pub panes: Vec<(PaneId, Rect)>,
    pub dividers: Vec<Divider>,
}

impl Side {
    pub const fn is_across(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    pub const fn is_before(self) -> bool {
        matches!(self, Self::Left | Self::Above)
    }

    pub fn half_of(self, rect: Rect) -> Rect {
        let width = (rect.width / 2.0).round();
        let height = (rect.height / 2.0).round();

        match self {
            Self::Left => Rect { width, ..rect },
            Self::Above => Rect { height, ..rect },

            Self::Right => Rect {
                x: rect.right() - width,
                width,
                ..rect
            },
            Self::Below => Rect {
                y: rect.bottom() - height,
                height,
                ..rect
            },
        }
    }

    pub fn nearest(rect: Rect, x: f32, y: f32, measure: &Measure) -> Option<Self> {
        let away = |from: f32, length: f32| {
            let deep = (length * EDGE).min(measure.of(DEEPEST_EDGE)).max(1.0);

            from / deep
        };

        [
            (Self::Left, away(x - rect.x, rect.width)),
            (Self::Right, away(rect.right() - x, rect.width)),
            (Self::Above, away(y - rect.y, rect.height)),
            (Self::Below, away(rect.bottom() - y, rect.height)),
        ]
        .into_iter()
        .filter(|(_, away)| (0.0..1.0).contains(away))
        .min_by(|(_, one), (_, other)| one.total_cmp(other))
        .map(|(side, _)| side)
    }
}

impl Split {
    pub fn panes(&self) -> Vec<PaneId> {
        match self {
            Self::One(pane) => vec![*pane],
            Self::Two { both, .. } => both.iter().flat_map(Self::panes).collect(),
        }
    }

    pub fn holds(&self, wanted: PaneId) -> bool {
        match self {
            Self::One(pane) => *pane == wanted,
            Self::Two { both, .. } => both.iter().any(|part| part.holds(wanted)),
        }
    }

    pub fn first(&self) -> PaneId {
        match self {
            Self::One(pane) => *pane,
            Self::Two { both, .. } => both[0].first(),
        }
    }

    pub fn shape<T>(&self, pane: &mut impl FnMut(PaneId) -> T) -> SplitShape<T> {
        match self {
            Self::One(id) => SplitShape::One(pane(*id)),
            Self::Two {
                is_across,
                share,
                both,
            } => SplitShape::Two {
                is_across: *is_across,
                share: *share,
                both: Box::new([both[0].shape(pane), both[1].shape(pane)]),
            },
        }
    }

    pub fn from_shape<T>(
        shape: SplitShape<T>,
        pane: &mut impl FnMut(T) -> Option<PaneId>,
    ) -> Option<Self> {
        match shape {
            SplitShape::One(leaf) => pane(leaf).map(Self::One),

            SplitShape::Two {
                is_across,
                share,
                both,
            } => {
                let [first, second] = *both;
                let share = clean_share(share);

                match (
                    Self::from_shape(first, pane),
                    Self::from_shape(second, pane),
                ) {
                    (Some(first), Some(second)) => Some(Self::Two {
                        is_across,
                        share,
                        both: Box::new([first, second]),
                    }),

                    (left, right) => left.or(right),
                }
            }
        }
    }

    pub fn join(&mut self, beside: PaneId, side: Side, other: Self) -> bool {
        match self {
            Self::One(pane) if *pane == beside => {
                let here = Self::One(beside);

                *self = Self::Two {
                    is_across: side.is_across(),
                    share: 0.5,
                    both: Box::new(if side.is_before() {
                        [other, here]
                    } else {
                        [here, other]
                    }),
                };
                true
            }

            Self::One(_) => false,

            Self::Two { both, .. } => {
                let [first, second] = &mut **both;

                if first.holds(beside) {
                    first.join(beside, side, other)
                } else {
                    second.join(beside, side, other)
                }
            }
        }
    }

    pub fn without(self, gone: PaneId) -> Option<Self> {
        match self {
            Self::One(pane) => (pane != gone).then_some(self),

            Self::Two {
                is_across,
                share,
                both,
            } => {
                let [first, second] = *both;

                match (first.without(gone), second.without(gone)) {
                    (Some(first), Some(second)) => Some(Self::Two {
                        is_across,
                        share,
                        both: Box::new([first, second]),
                    }),
                    (left, right) => left.or(right),
                }
            }
        }
    }

    pub fn swap(&mut self, one: PaneId, other: PaneId) {
        match self {
            Self::One(pane) if *pane == one => *pane = other,
            Self::One(pane) if *pane == other => *pane = one,
            Self::One(_) => {}
            Self::Two { both, .. } => both.iter_mut().for_each(|part| part.swap(one, other)),
        }
    }

    pub fn even_out(&mut self) {
        let Self::Two {
            is_across,
            share,
            both,
        } = self
        else {
            return;
        };

        let [first, second] = both
            .each_ref()
            .map(|part| part.count_along(*is_across) as f32);

        *share = first / (first + second);
        both.iter_mut().for_each(Self::even_out);
    }

    fn count_along(&self, wanted: bool) -> usize {
        match self {
            Self::Two {
                is_across, both, ..
            } if *is_across == wanted => both.iter().map(|part| part.count_along(wanted)).sum(),
            _ => 1,
        }
    }

    pub fn set_share(&mut self, divider: usize, wanted: f32) {
        self.with_divider(divider, &mut 0, &mut |share| *share = wanted);
    }

    fn with_divider(&mut self, wanted: usize, at: &mut usize, done: &mut impl FnMut(&mut f32)) {
        let Self::Two { share, both, .. } = self else {
            return;
        };

        if *at == wanted {
            done(share);
            *share = share.clamp(LEAST_SHARE, 1.0 - LEAST_SHARE);
        }

        *at += 1;

        for part in both.iter_mut() {
            part.with_divider(wanted, at, done);
        }
    }

    pub fn nudge(&mut self, pane: PaneId, side: Side, by: f32) -> bool {
        let Self::Two {
            is_across,
            share,
            both,
        } = self
        else {
            return false;
        };
        let Some(within) = both.iter_mut().find(|part| part.holds(pane)) else {
            return false;
        };

        if within.nudge(pane, side, by) {
            return true;
        }

        if *is_across != side.is_across() {
            return false;
        }

        let by = if side.is_before() { -by } else { by };

        *share = (*share + by).clamp(LEAST_SHARE, 1.0 - LEAST_SHARE);
        true
    }

    pub fn laid_out(&self, within: Rect, gap: f32) -> Parted {
        let mut parted = Parted::default();

        self.lay_out(within, gap, &mut parted);
        parted
    }

    fn lay_out(&self, within: Rect, gap: f32, into: &mut Parted) {
        let (is_across, share, both) = match self {
            Self::One(pane) => {
                into.panes.push((*pane, within));
                return;
            }

            Self::Two {
                is_across,
                share,
                both,
            } => (*is_across, *share, both),
        };
        let [first, second] = &**both;
        let whole = if is_across {
            within.width
        } else {
            within.height
        };

        let before = ((whole - gap) * share).round().max(0.0);
        let after = (whole - gap - before).max(0.0);

        let part = |from: f32, length: f32| {
            if is_across {
                Rect {
                    x: within.x + from,
                    width: length,
                    ..within
                }
            } else {
                Rect {
                    y: within.y + from,
                    height: length,
                    ..within
                }
            }
        };

        into.dividers.push(Divider {
            place: into.dividers.len(),
            is_across,
            rect: part(before, gap),
            within,
        });
        first.lay_out(part(0.0, before), gap, into);
        second.lay_out(part(before + gap, after), gap, into);
    }
}

impl Divider {
    pub fn is_at(&self, x: f32, y: f32, reach: f32) -> bool {
        self.reached(reach).holds(x, y)
    }

    fn reached(&self, reach: f32) -> Rect {
        if self.is_across {
            Rect {
                x: self.rect.x - reach,
                width: self.rect.width + 2.0 * reach,
                ..self.rect
            }
        } else {
            Rect {
                y: self.rect.y - reach,
                height: self.rect.height + 2.0 * reach,
                ..self.rect
            }
        }
    }

    pub fn share_at(&self, x: f32, y: f32) -> f32 {
        if self.is_across {
            (x - self.within.x) / self.within.width.max(1.0)
        } else {
            (y - self.within.y) / self.within.height.max(1.0)
        }
    }
}

impl Parted {
    pub fn beside(&self, pane: PaneId, side: Side) -> Option<PaneId> {
        let (_, from) = self.panes.iter().find(|(id, _)| *id == pane)?;
        let middle = (from.x + from.width / 2.0, from.y + from.height / 2.0);
        let gap_to = |rect: &Rect| match side {
            Side::Left => from.x - rect.right(),
            Side::Right => rect.x - from.right(),
            Side::Above => from.y - rect.bottom(),
            Side::Below => rect.y - from.bottom(),
        };
        let aside_of = |rect: &Rect| {
            let (at, start, end) = if side.is_across() {
                (middle.1, rect.y, rect.bottom())
            } else {
                (middle.0, rect.x, rect.right())
            };

            (start - at).max(at - end).max(0.0)
        };

        self.panes
            .iter()
            .filter(|(_, rect)| gap_to(rect) >= 0.0)
            .min_by(|(_, one), (_, other)| {
                (gap_to(one) + aside_of(one)).total_cmp(&(gap_to(other) + aside_of(other)))
            })
            .map(|(id, _)| *id)
    }
}

fn clean_share(share: f32) -> f32 {
    if share.is_finite() {
        share.clamp(LEAST_SHARE, 1.0 - LEAST_SHARE)
    } else {
        0.5
    }
}

#[cfg(test)]
mod tests {
    use super::{Side, Split, SplitShape};
    use crate::{Measure, PaneId, Rect};

    const WHOLE: Rect = Rect::new(0.0, 40.0, 1001.0, 601.0);

    fn three() -> (Split, [PaneId; 3]) {
        let panes = [(); 3].map(|()| PaneId::another());
        let [left, above, below] = panes;
        let mut split = Split::One(left);

        assert!(split.join(left, Side::Right, Split::One(above)));
        assert!(split.join(above, Side::Below, Split::One(below)));

        (split, panes)
    }

    #[test]
    fn panes_and_their_dividers_fill_the_whole_and_never_overlap() {
        let (mut split, _) = three();

        for share in [0.0, 0.33, 0.5, 1.0] {
            split.set_share(0, share);

            let parted = split.laid_out(WHOLE, 1.0);
            let rects = parted
                .panes
                .iter()
                .map(|(_, rect)| *rect)
                .chain(parted.dividers.iter().map(|divider| divider.rect));
            let covered: f32 = rects.map(|rect| rect.width * rect.height).sum();

            assert_eq!(covered, WHOLE.width * WHOLE.height);
            assert!(parted.panes.iter().all(|(_, rect)| rect.width > 90.0));
        }
    }

    #[test]
    fn a_pane_gone_leaves_its_room_to_the_one_beside_it() {
        let (split, [left, above, below]) = three();

        let two = split.without(above).unwrap();

        assert_eq!(two.panes(), [left, below]);

        let one = two.without(left).unwrap();

        assert_eq!(one, Split::One(below));
        assert_eq!(one.without(below), None);
    }

    #[test]
    fn the_pane_on_a_side_is_the_nearest_that_way() {
        let (split, [left, above, below]) = three();

        let parted = split.laid_out(WHOLE, 1.0);

        assert_eq!(parted.beside(above, Side::Below), Some(below));
        assert_eq!(parted.beside(below, Side::Above), Some(above));
        assert_eq!(parted.beside(below, Side::Left), Some(left));
        assert_eq!(parted.beside(left, Side::Left), None);
        assert!([above, below].contains(&parted.beside(left, Side::Right).unwrap()));
    }

    #[test]
    fn a_divider_goes_where_it_is_pulled_and_the_innermost_that_can_is_nudged() {
        let (mut split, [left, above, below]) = three();

        let [across, down] = split.laid_out(WHOLE, 1.0).dividers[..] else {
            panic!("three panes have two dividers");
        };

        assert!(across.is_at(498.0, 300.0, 4.0) && !across.is_at(480.0, 300.0, 4.0));

        split.set_share(down.place, down.share_at(700.0, 190.0));

        let height = |split: &Split| split.laid_out(WHOLE, 1.0).panes[1].1.height;

        assert_eq!(height(&split), 150.0);
        assert!(split.nudge(below, Side::Below, 0.25));
        assert!(height(&split) > 290.0);
        assert!(split.nudge(above, Side::Left, 0.1));
        assert!(split.laid_out(WHOLE, 1.0).panes[0].1.width < 410.0);
        assert!(!split.nudge(left, Side::Above, 0.1));
    }

    #[test]
    fn panes_evened_out_are_as_wide_as_each_other() {
        let panes = [(); 3].map(|()| PaneId::another());
        let mut split = Split::One(panes[0]);

        split.join(panes[0], Side::Right, Split::One(panes[1]));
        split.join(panes[1], Side::Right, Split::One(panes[2]));
        split.even_out();

        let widths = split
            .laid_out(WHOLE, 1.0)
            .panes
            .iter()
            .map(|(_, rect)| rect.width)
            .collect::<Vec<f32>>();

        assert_eq!(widths, [333.0; 3]);
    }

    #[test]
    fn panes_that_change_places_keep_the_shape() {
        let (mut split, [left, above, below]) = three();

        split.swap(left, below);

        assert_eq!(split.panes(), [below, above, left]);
    }

    #[test]
    fn only_near_an_edge_is_there_a_side_to_land_on() {
        let measure = Measure::like(1.0, 8.0, 17.0);
        let near = |x, y| Side::nearest(WHOLE, x, y, &measure);

        assert_eq!(near(20.0, 300.0), Some(Side::Left));
        assert_eq!(near(980.0, 300.0), Some(Side::Right));
        assert_eq!(near(500.0, 60.0), Some(Side::Above));
        assert_eq!(near(500.0, 630.0), Some(Side::Below));
        assert_eq!(near(500.0, 340.0), None);
        assert_eq!(near(-5.0, 340.0), None);
        assert_eq!(
            Side::Right.half_of(WHOLE),
            Rect::new(500.0, 40.0, 501.0, 601.0)
        );
    }

    #[test]
    fn a_split_comes_back_from_its_shape_and_drops_missing_panes() {
        let (mut split, [left, above, below]) = three();

        split.set_share(0, 0.3);
        split.set_share(1, 0.7);

        let shape = split.shape(&mut |id| id);
        let back = Split::from_shape(shape.clone(), &mut Some).unwrap();

        assert_eq!(back, split);

        let pruned = Split::from_shape(shape, &mut |id| (id != above).then_some(id)).unwrap();

        assert_eq!(pruned.panes(), [left, below]);

        let clamped = Split::from_shape(
            SplitShape::Two {
                is_across: true,
                share: f32::NAN,
                both: Box::new([SplitShape::One(left), SplitShape::One(below)]),
            },
            &mut Some,
        )
        .unwrap();

        assert_eq!(
            clamped,
            Split::Two {
                is_across: true,
                share: 0.5,
                both: Box::new([Split::One(left), Split::One(below)]),
            }
        );
    }
}
