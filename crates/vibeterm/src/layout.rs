use vibeterm_core::{CellSize, GridSize, PixelSize};
use vibeterm_ui::{Chrome, ChromeLook, Design, Measure, Panel, Rect, Room, Tabs};
use vibeterm_wayland::{Can, Margins, SCALE_ONE, Sides, States};

const SHADOW: u32 = 24;
const GRIP: u32 = 8;
const CORNER: f64 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extent {
    pub width: u32,
    pub height: u32,
    pub scale: u32,
    pub states: States,
    pub can: Can,
    pub is_see_through: bool,
}

impl Extent {
    pub fn is_floating(&self) -> bool {
        !self.states.is_maximized
            && !self.states.is_full_screen
            && self.states.tiled == Sides::default()
    }

    pub fn margins(&self) -> Margins {
        if self.states.is_maximized || self.states.is_full_screen || !self.is_see_through {
            return Margins::default();
        }

        let reach = |is_tiled: bool| if is_tiled { 0 } else { SHADOW };
        let tiled = self.states.tiled;

        Margins {
            left: reach(tiled.left),
            right: reach(tiled.right),
            top: reach(tiled.top),
            bottom: reach(tiled.bottom),
        }
    }

    pub const fn grip(&self) -> u32 {
        GRIP
    }

    pub fn factor(&self) -> f32 {
        self.scale as f32 / SCALE_ONE as f32
    }

    pub fn pixels(&self, length: u32) -> u32 {
        (length * self.scale + SCALE_ONE / 2) / SCALE_ONE
    }

    pub fn whole(&self) -> (u32, u32) {
        let margins = self.margins();

        (
            self.pixels(self.width + margins.left + margins.right),
            self.pixels(self.height + margins.top + margins.bottom),
        )
    }

    pub fn window(&self) -> Rect {
        let margins = self.margins();
        let (width, height) = self.whole();
        let left = self.pixels(margins.left);
        let top = self.pixels(margins.top);

        Rect::new(
            left as f32,
            top as f32,
            (width - left - self.pixels(margins.right)) as f32,
            (height - top - self.pixels(margins.bottom)) as f32,
        )
    }

    pub fn radius(&self, design: Design) -> f32 {
        let radius = match design {
            Design::Ledger => 5.0,
            Design::Island => 16.0,
            _ => 12.0,
        };

        if self.is_floating() && self.is_see_through {
            (radius * self.factor()).round()
        } else {
            0.0
        }
    }

    pub fn shadow(&self) -> f32 {
        if self.is_floating() && self.is_see_through {
            self.pixels(SHADOW) as f32
        } else {
            0.0
        }
    }

    pub fn within(&self, x: f64, y: f64) -> (f32, f32) {
        let margins = self.margins();
        let factor = f64::from(self.scale) / f64::from(SCALE_ONE);

        (
            ((x - f64::from(margins.left)) * factor) as f32,
            ((y - f64::from(margins.top)) * factor) as f32,
        )
    }

    pub fn edges_at(&self, x: f64, y: f64) -> Option<Sides> {
        let margins = self.margins();

        if margins.is_empty() {
            return None;
        }

        let x = x - f64::from(margins.left);
        let y = y - f64::from(margins.top);
        let width = f64::from(self.width);
        let height = f64::from(self.height);

        let is_past = Sides {
            left: margins.left > 0 && x < 0.0,
            right: margins.right > 0 && x >= width,
            top: margins.top > 0 && y < 0.0,
            bottom: margins.bottom > 0 && y >= height,
        };

        if is_past == Sides::default() {
            return None;
        }

        Some(Sides {
            left: margins.left > 0 && x < CORNER,
            right: margins.right > 0 && x >= width - CORNER,
            top: margins.top > 0 && y < CORNER,
            bottom: margins.bottom > 0 && y >= height - CORNER,
        })
    }

    pub fn chrome_look(&self) -> ChromeLook {
        ChromeLook {
            can_minimize: self.can.minimize,
            can_maximize: self.can.maximize,
            is_maximized: self.states.is_maximized,
            is_active: self.states.is_active,
            ..ChromeLook::default()
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arranged {
    pub design: Design,
    pub padding: u16,
    pub has_marks: bool,
    pub has_the_panel: bool,
}

impl Arranged {
    fn margin(&self, cell: CellSize, measure: &Measure) -> f32 {
        let padding = measure.of(f32::from(self.padding));

        if !self.has_marks {
            return padding;
        }

        padding.max(match self.design {
            Design::Hairline => measure.of(12.0),
            Design::Beside => measure.of(14.0),
            Design::Rail => measure.of(16.0),
            Design::Island => measure.of(18.0),
            Design::Ledger => cell.width.get() as f32 + measure.of(10.0),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub chrome: Option<Chrome>,
    pub room: Room,
    pub window: Rect,
    pub body: Rect,
    pub cells: Rect,
    pub margin: f32,
    pub grid: GridSize,
    pub cell: CellSize,
}

impl Layout {
    pub fn of(
        extent: &Extent,
        tabs: &Tabs,
        measure: &Measure,
        cell: CellSize,
        arranged: &Arranged,
        look: ChromeLook,
    ) -> Self {
        let Rect { width, height, .. } = extent.window();

        let window = Rect::new(0.0, 0.0, width, height);
        let design = arranged.design;
        let has_tabs_shown = !extent.states.is_full_screen || tabs.open().len() > 1;
        let has_chrome = has_tabs_shown || arranged.has_the_panel;

        let chrome = has_chrome.then(|| Chrome::laid_out(design, tabs, window, measure, look));
        let around = chrome.as_ref().map_or(window, |chrome| chrome.body);

        let beside = if arranged.has_the_panel {
            Panel::beside_the_terminal(design, around, measure)
        } else {
            0.0
        };
        let body = if has_tabs_shown || beside > 0.0 {
            Rect {
                width: (around.width - beside).max(1.0),
                ..around
            }
        } else {
            window
        };

        let padding = measure.of(f32::from(arranged.padding));
        let margin = arranged.margin(cell, measure);

        let grid = GridSize::fitting(
            PixelSize {
                width: (body.width - margin - padding).max(0.0) as u32,
                height: (body.height - 2.0 * padding).max(0.0) as u32,
            },
            cell,
        );
        let PixelSize { width, height } = grid.in_pixels(cell);

        Self {
            room: Room::within(chrome.as_ref(), design, window, around),
            chrome,
            window,
            body,
            cells: Rect::new(
                body.x + margin,
                body.y + padding,
                width as f32,
                height as f32,
            ),
            margin,
            grid,
            cell,
        }
    }

    pub fn size_for(
        grid: GridSize,
        cell: CellSize,
        arranged: &Arranged,
        measure: &Measure,
    ) -> (u32, u32) {
        let PixelSize { width, height } = grid.in_pixels(cell);
        let padding = measure.of(f32::from(arranged.padding));

        let across = width as f32 + arranged.margin(cell, measure) + padding;
        let (beside, above) = Chrome::room_taken(arranged.design, across, measure);
        let down = height as f32 + 2.0 * padding + above;

        (
            ((across + beside) / measure.scale).ceil() as u32,
            (down / measure.scale).ceil() as u32,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU16, NonZeroU32};

    use vibeterm_core::{CellSize, GridSize};
    use vibeterm_ui::{Design, Measure, Tabs};
    use vibeterm_wayland::{Can, Sides, States};

    use super::{Arranged, Extent, Layout, SHADOW};

    const CELL: CellSize = CellSize {
        width: NonZeroU32::new(9).unwrap(),
        height: NonZeroU32::new(19).unwrap(),
    };

    fn floating(scale: u32) -> Extent {
        Extent {
            width: 800,
            height: 500,
            scale,
            states: States::default(),
            can: Can::default(),
            is_see_through: true,
        }
    }

    fn measure(scale: f32) -> Measure {
        Measure::like(scale, (8.0 * scale).round(), (17.0 * scale).round())
    }

    #[test]
    fn a_window_asked_to_hold_a_grid_holds_it_at_every_scale() {
        for scale in [120, 150, 180, 210, 240] {
            let measure = measure(scale as f32 / 120.0);
            let tabs = Tabs::with_one(String::new());
            let wide = GridSize {
                columns: NonZeroU16::new(130).unwrap(),
                rows: NonZeroU16::new(40).unwrap(),
            };

            for design in Design::ALL {
                let arranged = Arranged {
                    design,
                    padding: 8,
                    has_marks: true,
                    has_the_panel: false,
                };
                let (width, height) = Layout::size_for(wide, CELL, &arranged, &measure);

                let extent = Extent {
                    width,
                    height,
                    ..floating(scale)
                };
                let layout = Layout::of(
                    &extent,
                    &tabs,
                    &measure,
                    CELL,
                    &arranged,
                    extent.chrome_look(),
                );

                assert_eq!(layout.grid, wide, "{design:?} at {scale}");
            }
        }
    }

    #[test]
    fn settings_over_a_full_screen_leave_the_terminal_its_size() {
        let tabs = Tabs::with_one(String::new());
        let measure = measure(1.0);
        let extent = Extent {
            states: States {
                is_full_screen: true,
                ..States::default()
            },
            ..floating(120)
        };

        for design in Design::ALL
            .into_iter()
            .filter(|design| *design != Design::Beside)
        {
            let [without, with] = [false, true].map(|has_the_panel| {
                let arranged = Arranged {
                    design,
                    padding: 8,
                    has_marks: true,
                    has_the_panel,
                };

                Layout::of(
                    &extent,
                    &tabs,
                    &measure,
                    CELL,
                    &arranged,
                    extent.chrome_look(),
                )
            });

            assert_eq!(with.grid, without.grid, "{design:?}");
            assert!(with.chrome.is_some() && without.chrome.is_none());
        }
    }

    #[test]
    fn settings_beside_the_terminal_leave_it_room_and_the_others_leave_it_as_it_is() {
        let tabs = Tabs::with_one(String::new());
        let measure = measure(1.0);
        let extent = Extent {
            width: 1140,
            height: 680,
            ..floating(120)
        };

        for design in Design::ALL {
            let columns = |has_the_panel: bool| {
                let arranged = Arranged {
                    design,
                    padding: 8,
                    has_marks: true,
                    has_the_panel,
                };

                Layout::of(
                    &extent,
                    &tabs,
                    &measure,
                    CELL,
                    &arranged,
                    extent.chrome_look(),
                )
                .grid
                .columns
                .get()
            };

            if design == Design::Beside {
                assert!((60..columns(false)).contains(&columns(true)));
            } else {
                assert_eq!(columns(true), columns(false), "{design:?}");
            }
        }
    }

    #[test]
    fn a_window_that_fills_its_place_has_no_shadow_and_no_edges() {
        let maximized = Extent {
            states: States {
                is_maximized: true,
                ..States::default()
            },
            ..floating(120)
        };

        assert_eq!(maximized.whole(), (800, 500));
        assert_eq!(maximized.radius(Design::Beside), 0.0);
        assert_eq!(maximized.edges_at(0.0, 0.0), None);
    }

    #[test]
    fn a_tiled_side_keeps_no_margin_and_the_others_do() {
        let tiled = Extent {
            states: States {
                tiled: Sides {
                    left: true,
                    ..Sides::default()
                },
                ..States::default()
            },
            ..floating(120)
        };
        let margins = tiled.margins();

        assert_eq!((margins.left, margins.right), (0, SHADOW));
    }

    #[test]
    fn a_window_is_resized_by_its_outside_and_near_a_corner_by_both_sides() {
        let extent = floating(120);
        let edge = f64::from(SHADOW);

        assert_eq!(extent.edges_at(edge + 1.0, edge + 1.0), None);
        assert_eq!(
            extent.edges_at(edge - 3.0, edge + 200.0),
            Some(Sides {
                left: true,
                ..Sides::default()
            })
        );
        assert_eq!(
            extent.edges_at(edge - 3.0, edge + 4.0),
            Some(Sides {
                left: true,
                top: true,
                ..Sides::default()
            })
        );
    }
}
