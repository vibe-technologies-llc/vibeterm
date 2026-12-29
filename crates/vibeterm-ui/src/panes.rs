use vibeterm_config::Design;

use crate::{
    Along, Divider, Glider, Icon, Ink, Landing, Measure, Moving, PaneId, Rect, Size, Sketch, State,
    Tab, Tint, chrome::draw_state,
};

const BAR: f32 = 26.0;
const ASIDE: f32 = 10.0;
const STATE: f32 = 16.0;
const BUTTON: f32 = 20.0;
const WIDEST_TAG: f32 = 240.0;
const LANDS_ON: f32 = 0.1;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum PanePart {
    Bar(PaneId),
    Close(PaneId),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PaneBar {
    pub pane: PaneId,
    pub rect: Rect,
    closing: Rect,
}

#[derive(Clone, Copy, Debug)]
pub struct Panes<'a> {
    pub design: Design,
    pub tab: &'a Tab,
    pub bars: &'a [PaneBar],
    pub dividers: &'a [Divider],
    pub pointed: Option<PanePart>,
    pub pulled: Option<usize>,
    pub is_active: bool,
}

impl PaneBar {
    pub fn height(design: Design, measure: &Measure) -> f32 {
        match design {
            Design::Ledger => measure.plain.height + measure.of(5.0),
            _ => measure.of(BAR),
        }
    }

    pub fn over(pane: PaneId, body: Rect, design: Design, measure: &Measure) -> Self {
        let rect = Rect {
            height: Self::height(design, measure).min(body.height),
            ..body
        };
        let side = measure.of(BUTTON).min(rect.height);

        let right = Rect {
            x: rect.right() - side - measure.of(4.0),
            width: side,
            ..rect
        };

        Self {
            pane,
            rect,
            closing: right.centered(side, side),
        }
    }

    pub fn part_at(&self, x: f32, y: f32) -> Option<PanePart> {
        if self.closing.holds(x, y) {
            Some(PanePart::Close(self.pane))
        } else {
            self.rect.holds(x, y).then_some(PanePart::Bar(self.pane))
        }
    }

    fn draw(&self, panes: &Panes<'_>, on: &mut Sketch<'_>) {
        let Some(pane) = panes.tab.pane(self.pane) else {
            return;
        };

        let wear = *on.wear;
        let is_focused = panes.tab.focused() == self.pane && panes.is_active;
        let is_pointed = matches!(
            panes.pointed,
            Some(PanePart::Bar(id) | PanePart::Close(id)) if id == self.pane
        );

        let behind = if is_pointed && !is_focused {
            wear.raised
        } else {
            wear.ground
        };
        let ink = Ink::of(
            if is_focused || is_pointed {
                wear.text
            } else {
                wear.faint
            },
            behind,
        );

        let line = if is_focused {
            (on.of(2.0).max(1.0), wear.accent)
        } else {
            (on.thin(), wear.line)
        };

        on.fill(self.rect, behind, 0.0);
        on.fill(
            Rect {
                y: self.rect.bottom() - line.0,
                height: line.0,
                ..self.rect
            },
            line.1,
            0.0,
        );

        let mut left = self.rect.x + on.of(ASIDE);

        if pane.state() != State::Idle {
            let side = on.of(STATE);

            draw_state(
                pane.state(),
                Rect {
                    x: left,
                    width: side,
                    ..self.rect
                },
                behind,
                on,
            );
            left += side + on.of(6.0);
        }

        let mut right = self.closing.x - on.of(4.0);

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

        let room = (right - left).max(0.0);
        let title = on
            .measure
            .fitted_at_both_ends(&pane.name.whole, room, false);

        on.left(
            Rect {
                x: left,
                width: room,
                ..self.rect
            },
            &title,
            ink,
        );

        if is_pointed || is_focused {
            let is_closing = panes.pointed == Some(PanePart::Close(self.pane));
            let behind = if is_closing { wear.off } else { behind };
            let radius = if panes.design == Design::Ledger {
                0.0
            } else {
                on.of(5.0)
            };

            on.glow(
                PanePart::Close(self.pane),
                self.closing,
                behind,
                radius,
                is_closing,
            );
            on.icon_within(
                self.closing,
                11.0,
                Icon::Close,
                if is_pointed { wear.text } else { wear.faint },
                behind,
            );
        }
    }
}

impl Panes<'_> {
    pub fn draw(&self, on: &mut Sketch<'_>) {
        for bar in self.bars {
            bar.draw(self, on);
        }

        for divider in self.dividers {
            let colour = if self.pulled == Some(divider.place) {
                on.wear.accent
            } else {
                on.wear.line
            };

            on.fill(divider.rect, colour, 0.0);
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

    pub fn draw(self, design: Design, panes: &[(PaneId, Rect)], on: &mut Sketch<'_>) {
        let Some(rect) = self.covers(panes) else {
            return;
        };
        let radius = if design == Design::Ledger {
            0.0
        } else {
            on.of(8.0)
        };
        let rect = rect.inset(on.of(6.0));
        let accent = on.wear.accent;

        on.moving(Moving::Gliding {
            who: Glider::Landing,
            along: Along::Both,
            rect,
            tint: Tint::solid(accent).faded(LANDS_ON),
            radius,
            lifted: None,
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

pub fn draw_what_is_pulled(
    title: &str,
    at: (f32, f32),
    design: Design,
    window: Rect,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let aside = on.of(ASIDE);
    let title = on
        .measure
        .fitted_at_both_ends(title, on.of(WIDEST_TAG), false);

    let width = on.measure.width_of(&title) + 2.0 * aside;
    let height = PaneBar::height(design, on.measure);
    let within = |at: f32, length: f32, whole: f32| at.min(whole - length).max(0.0).round();

    let rect = Rect::new(
        within(at.0 + aside, width, window.width),
        within(at.1 + aside, height, window.height),
        width,
        height,
    );
    let radius = if design == Design::Ledger {
        0.0
    } else {
        on.of(7.0)
    };

    on.card(rect, wear.lifted, radius);
    on.middle(rect, &title, Ink::of(wear.text, wear.lifted));
}

#[cfg(test)]
mod tests {
    use vibeterm_config::Design;
    use vibeterm_theme::Catalog;

    use super::{PaneBar, PanePart, Panes, draw_what_is_pulled};
    use crate::{Landing, Measure, Pane, Rect, Shape, Side, Sketch, Tab, Wear, Working};

    const BODY: Rect = Rect::new(0.0, 36.0, 901.0, 500.0);

    fn split() -> Tab {
        let mut tab = Tab::of(Pane::new("claude".to_owned()));
        let other = Tab::of(Pane::new("fish /a/rather/long/folder".to_owned()));

        tab.join(other, tab.focused(), Side::Right);
        tab
    }

    #[test]
    fn in_every_design_a_bar_is_pulled_by_its_title_and_closed_at_its_end() {
        let measure = Measure::like(1.0, 8.0, 17.0);
        let pane = split().focused();

        for design in Design::ALL {
            let bar = PaneBar::over(pane, BODY, design, &measure);

            assert_eq!(bar.part_at(40.0, 40.0), Some(PanePart::Bar(pane)));
            assert_eq!(bar.part_at(890.0, 48.0), Some(PanePart::Close(pane)));
            assert_eq!(bar.part_at(40.0, 100.0), None);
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

        for (design, is_filled) in Design::ALL
            .into_iter()
            .zip([true, false].into_iter().cycle())
        {
            tab.is_filled_by_one = is_filled;

            let parted = tab.split().laid_out(BODY, 1.0);
            let bars: Vec<PaneBar> = parted
                .panes
                .iter()
                .map(|(pane, rect)| PaneBar::over(*pane, *rect, design, &measure))
                .collect();
            let mut sketch = Sketch::new(&wear, &measure);

            Panes {
                design,
                tab: &tab,
                bars: &bars,
                dividers: &parted.dividers,
                pointed: Some(PanePart::Close(first)),
                pulled: Some(0),
                is_active: true,
            }
            .draw(&mut sketch);
            draw_what_is_pulled("claude", (890.0, 530.0), design, BODY, &mut sketch);

            for shape in &sketch.shapes {
                if let Shape::Fill { rect, .. } = shape {
                    assert!(rect.right() <= BODY.right(), "{design:?} {rect:?}");
                    assert!(rect.bottom() <= BODY.bottom(), "{design:?} {rect:?}");
                }
            }

            let landing = Landing::Beside(first, Side::Below)
                .covers(&parted.panes)
                .unwrap();

            assert_eq!((landing.x, landing.y), (0.0, 286.0));
        }
    }
}
