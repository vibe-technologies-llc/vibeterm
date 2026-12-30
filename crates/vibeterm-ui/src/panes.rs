use crate::{
    Along, Divider, Entrance, Glider, Icon, Ink, Landing, Measure, Moving, PaneId, Rect, Side,
    Size, Sketch, Split, State, Tab, Tint,
    chrome::{draw_host, draw_name, draw_state, width_of_a_host},
    split::Parted,
};

pub const CARD_RADIUS: f32 = 10.0;

const BAR: f32 = 30.0;
const AROUND: f32 = 8.0;
const GRIP: f32 = 3.0;
const LONGEST_GRIP: f32 = 40.0;
const ASIDE: f32 = 10.0;
const STATE: f32 = 16.0;
const BUTTON: f32 = 22.0;
const RING_BEGINS_AT: f32 = 2.0;
const CROSS_ENDS_AT: f32 = 16.0;
const WIDEST_TAG: f32 = 240.0;
const LEAST_BESIDE_A_HOST: f32 = 40.0;
const LANDS_ON: f32 = 0.1;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum PanePart {
    Bar(PaneId),
    Fill(PaneId),
    Close(PaneId),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneBar {
    pub pane: PaneId,
    pub rect: Rect,
    aside: f32,
    filling: Rect,
    closing: Rect,
}

#[derive(Clone, Copy, Debug)]
pub struct Panes<'a> {
    pub tab: &'a Tab,
    pub bars: &'a [PaneBar],
    pub dividers: &'a [Divider],
    pub pointed: Option<PanePart>,
    pub pulled: Option<usize>,
    pub is_active: bool,
    pub hearing: &'a [PaneId],
    pub tells_hosts: bool,
    pub tells_progress: bool,
}

impl PanePart {
    pub const fn pane(self) -> PaneId {
        let (Self::Bar(pane) | Self::Fill(pane) | Self::Close(pane)) = self;

        pane
    }
}

impl PaneBar {
    pub fn height(measure: &Measure) -> f32 {
        measure.of(BAR)
    }

    pub fn over(pane: PaneId, body: Rect, aside: f32, measure: &Measure) -> Self {
        let rect = Rect {
            height: Self::height(measure).min(body.height),
            ..body
        };
        let side = measure.of(BUTTON).min(rect.height);

        let closing = Rect {
            x: rect.right() - aside - measure.of(CROSS_ENDS_AT),
            width: side,
            ..rect
        }
        .centered(side, side);

        Self {
            pane,
            rect,
            aside,
            filling: closing.moved(-side - measure.of(1.0), 0.0),
            closing,
        }
    }

    pub fn part_at(&self, x: f32, y: f32) -> Option<PanePart> {
        if self.closing.holds(x, y) {
            Some(PanePart::Close(self.pane))
        } else if self.filling.holds(x, y) {
            Some(PanePart::Fill(self.pane))
        } else {
            self.rect.holds(x, y).then_some(PanePart::Bar(self.pane))
        }
    }

    fn draw(&self, panes: &Panes<'_>, on: &mut Sketch<'_>) {
        let Some(pane) = panes.tab.pane(self.pane) else {
            return;
        };

        let wear = *on.wear;
        let behind = wear.ground;
        let is_focused = panes.tab.focused() == self.pane && panes.is_active;
        let is_pointed = panes.pointed.is_some_and(|part| part.pane() == self.pane);

        let ink = Ink::of(
            if is_focused || is_pointed || pane.state() == State::Waiting {
                wear.text
            } else {
                wear.faint
            },
            behind,
        );

        let sign = Rect {
            x: self.rect.x + self.aside - on.of(RING_BEGINS_AT),
            width: on.of(STATE),
            ..self.rect
        };
        let mut left = sign.right() + on.of(6.0);
        let mut right = self.filling.x - on.of(4.0);

        let is_on_a_pill = panes.tells_progress && pane.on_a_pill().is_some();
        let state = if is_on_a_pill {
            State::Idle
        } else {
            pane.state()
        };

        draw_state(state, sign, behind, on);

        if panes.tab.is_typing_in_all() && panes.hearing.contains(&self.pane) {
            let badge = Rect {
                x: left,
                width: on.of(14.0),
                ..self.rect
            };

            on.icon(
                on.measure.beside_the_letters(badge, 14.0),
                Icon::Together,
                wear.together,
                behind,
            );
            left = badge.right() + on.of(6.0);
        }

        if panes.tab.is_filled_by_one {
            let told = format!("1 of {}", panes.tab.panes().len());
            let within = Rect {
                x: left,
                width: (right - left).max(0.0),
                ..self.rect
            };

            right -= on.right(
                within,
                &told,
                Ink::of(wear.faint, behind).sized(Size::Small),
            ) + on.of(8.0);
        }

        let host = pane.host.as_ref().filter(|host| {
            panes.tells_hosts
                && right - left >= width_of_a_host(host, on.measure) + on.of(LEAST_BESIDE_A_HOST)
        });

        if let Some(host) = host {
            left += draw_host(
                host,
                Rect {
                    x: left,
                    ..self.rect
                },
                on,
            ) + on.of(6.0);
        }

        let name = host.map_or_else(|| pane.name.clone(), |host| pane.name.beside(host));

        draw_name(
            &name,
            Rect {
                x: left,
                width: (right - left).max(0.0),
                ..self.rect
            },
            ink,
            on,
        );

        let fills = if panes.tab.is_filled_by_one {
            Icon::Restore
        } else {
            Icon::Maximize
        };

        for (part, rect, icon) in [
            (PanePart::Fill(self.pane), self.filling, fills),
            (PanePart::Close(self.pane), self.closing, Icon::Close),
        ] {
            let is_at_it = panes.pointed == Some(part);
            let behind = if is_at_it { wear.lifted } else { behind };

            on.glow(part, rect, behind, on.of(5.0), is_at_it);

            if is_pointed || is_focused {
                on.icon(
                    on.measure.beside_the_letters(rect, 11.0),
                    icon,
                    if is_pointed { wear.text } else { wear.faint },
                    behind,
                );
            }
        }
    }
}

impl Panes<'_> {
    pub fn draw(&self, on: &mut Sketch<'_>) {
        for bar in self.bars {
            on.enter(Entrance::Pane(bar.pane), (0.0, 0.0));
            bar.draw(self, on);
            on.entered();
        }

        for divider in self.dividers {
            let is_pulled = self.pulled == Some(divider.place);
            let thick = on.of(GRIP).max(2.0);
            let long = on.of(LONGEST_GRIP);

            let grip = if divider.is_across {
                divider.rect.centered(thick, long.min(divider.rect.height))
            } else {
                divider.rect.centered(long.min(divider.rect.width), thick)
            };

            on.glow(
                ("divider", divider.place),
                grip,
                on.wear.accent,
                thick / 2.0,
                is_pulled,
            );
        }
    }
}

impl Landing {
    pub fn covers(self, panes: &[(PaneId, Rect)]) -> Option<Rect> {
        let (pane, side) = match self {
            Self::Beside(pane, side) => (pane, Some(side)),
            Self::InPlaceOf(pane) => (pane, None),
        };
        let (_, rect) = panes.iter().find(|(id, _)| *id == pane)?;

        Some(side.map_or(*rect, |side| side.half_of(*rect)))
    }

    pub fn draw(rect: Rect, on: &mut Sketch<'_>) {
        let radius = on.of(CARD_RADIUS);
        let accent = on.wear.accent;

        on.moving(Moving::Gliding {
            who: Glider::Landing,
            along: Along::Both,
            rect,
            tint: Tint::solid(accent).faded(LANDS_ON),
            radius,
            is_held: false,
        });
        on.moving(Moving::Ring {
            who: Glider::LandingEdge,
            rect,
            tint: Tint::solid(accent),
            radius,
            width: on.of(2.0).max(1.0),
        });
    }
}

pub fn in_cards(split: &Split, body: Rect, least: (f32, f32), measure: &Measure) -> Parted {
    split.laid_out_with_least(one_card(body, measure), measure.of(AROUND), least)
}

pub fn has_room_to_part(card: Rect, side: Side, least: (f32, f32), measure: &Measure) -> bool {
    let (whole, least) = if side.is_across() {
        (card.width, least.0)
    } else {
        (card.height, least.1)
    };

    whole >= 2.0 * least + measure.of(AROUND)
}

pub fn one_card(body: Rect, measure: &Measure) -> Rect {
    body.inset(measure.of(AROUND))
}

pub fn production_line(body: Rect, aside: f32, is_under_a_bar: bool, measure: &Measure) -> Rect {
    const THICK: f32 = 3.0;

    let height = measure.of(THICK).max(THICK).round();
    let under = measure.of(if is_under_a_bar { -THICK } else { THICK });

    Rect::new(
        body.x + aside,
        body.y + under,
        (body.width - 2.0 * aside).max(0.0),
        height,
    )
}

pub fn draw_what_is_pulled(title: &str, at: (f32, f32), window: Rect, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let aside = on.of(ASIDE);
    let title = on
        .measure
        .fitted_at_both_ends(title, on.of(WIDEST_TAG), false);

    let width = on.measure.width_of(&title) + 2.0 * aside;
    let height = PaneBar::height(on.measure);
    let within = |at: f32, length: f32, whole: f32| at.min(whole - length).max(0.0).round();

    let rect = Rect::new(
        within(at.0 + aside, width, window.width),
        within(at.1 + aside, height, window.height),
        width,
        height,
    );

    on.card(rect, wear.lifted, on.of(7.0));
    on.middle(rect, &title, Ink::of(wear.text, wear.lifted));
}

#[cfg(test)]
mod tests {
    use vibeterm_theme::Catalog;

    use super::{PaneBar, PanePart, Panes, draw_what_is_pulled, in_cards, production_line};
    use crate::{Landing, Measure, Pane, Rect, Shape, Side, Sketch, Tab, Wear, Working};

    const BODY: Rect = Rect::new(0.0, 36.0, 901.0, 500.0);

    fn split() -> Tab {
        let mut tab = Tab::of(Pane::new("claude".to_owned()));
        let other = Tab::of(Pane::new("fish /a/rather/long/folder".to_owned()));

        tab.join(other, tab.focused(), Side::Right);
        tab
    }

    #[test]
    fn a_bar_is_pulled_by_its_title_and_closed_at_its_end() {
        let measure = Measure::like(1.0, 8.0, 17.0);
        let pane = split().focused();

        let bar = PaneBar::over(pane, BODY, 11.0, &measure);

        assert_eq!(bar.part_at(40.0, 40.0), Some(PanePart::Bar(pane)));
        assert_eq!(bar.part_at(886.0, 50.0), Some(PanePart::Close(pane)));
        assert_eq!(bar.part_at(862.0, 50.0), Some(PanePart::Fill(pane)));
        assert_eq!(bar.part_at(40.0, 100.0), None);
    }

    #[test]
    fn a_line_under_the_bar_of_a_pane_leaves_as_much_above_the_name_as_below_it() {
        const EDGE: f32 = 2.0;

        for scale in [1.0, 1.5, 2.0] {
            let measure = Measure::like(scale, 8.0 * scale, (16.0 * scale).round());
            let card = Rect::new(0.0, 0.0, 800.0, 400.0);

            let bar = Rect {
                height: PaneBar::height(&measure),
                ..card
            };
            let body = Rect {
                y: bar.bottom(),
                ..card
            };

            let line = production_line(body, 10.0, true, &measure);
            let letters = &measure.plain;
            let name = letters.top_within(bar.y, bar.height) + letters.baseline - letters.capital;

            let above = name - measure.of(EDGE);
            let below = line.y - name - letters.capital;

            assert!((above - below).abs() <= scale + 1.0, "{above} {below}");
        }
    }

    #[test]
    fn everything_about_panes_is_drawn_within_their_tab() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = Measure::like(1.0, 8.0, 17.0);
        let mut tab = split();

        let first = tab.panes()[0].id;

        tab.pane_mut(first).unwrap().working = Working::Waiting;

        for is_filled in [true, false] {
            tab.is_filled_by_one = is_filled;

            let parted = in_cards(tab.split(), BODY, (0.0, 0.0), &measure);
            let bars: Vec<PaneBar> = parted
                .panes
                .iter()
                .map(|(pane, rect)| PaneBar::over(*pane, *rect, 11.0, &measure))
                .collect();
            let mut sketch = Sketch::new(&wear, &measure);

            Panes {
                tab: &tab,
                bars: &bars,
                dividers: &parted.dividers,
                pointed: Some(PanePart::Close(first)),
                pulled: Some(0),
                is_active: true,
                hearing: &[],
                tells_hosts: true,
                tells_progress: true,
            }
            .draw(&mut sketch);
            draw_what_is_pulled("claude", (890.0, 530.0), BODY, &mut sketch);

            for shape in &sketch.shapes {
                if let Shape::Fill { rect, .. } = shape {
                    assert!(rect.right() <= BODY.right(), "{rect:?}");
                    assert!(rect.bottom() <= BODY.bottom(), "{rect:?}");
                }
            }

            let landing = Landing::Beside(first, Side::Below)
                .covers(&parted.panes)
                .unwrap();

            assert_eq!((landing.x, landing.y), (8.0, 286.0));
        }
    }

    #[test]
    fn the_together_sign_appears_only_on_panes_that_hear_and_never_when_filled() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = Measure::like(1.0, 8.0, 17.0);
        let mut tab = split();

        let first = tab.panes()[0].id;
        let second = tab.panes()[1].id;
        let parted = in_cards(tab.split(), BODY, (0.0, 0.0), &measure);
        let bars: Vec<PaneBar> = parted
            .panes
            .iter()
            .map(|(pane, rect)| PaneBar::over(*pane, *rect, 11.0, &measure))
            .collect();

        let signs = |tab: &Tab, hearing: &[crate::PaneId]| -> usize {
            let mut sketch = Sketch::new(&wear, &measure);

            Panes {
                tab,
                bars: &bars,
                dividers: &parted.dividers,
                pointed: None,
                pulled: None,
                is_active: true,
                hearing,
                tells_hosts: true,
                tells_progress: true,
            }
            .draw(&mut sketch);

            sketch
                .shapes
                .iter()
                .filter(|shape| {
                    matches!(
                        shape,
                        Shape::Icon {
                            icon: crate::Icon::Together,
                            ..
                        }
                    )
                })
                .count()
        };

        assert_eq!(signs(&tab, &[first, second]), 0);

        tab.types_in_all = true;

        assert_eq!(signs(&tab, &[first, second]), 2);
        assert_eq!(signs(&tab, &[first]), 1);

        tab.is_filled_by_one = true;

        assert_eq!(signs(&tab, &[first, second]), 0);
    }
}
