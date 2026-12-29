use vibeterm_core::{CellSize, GridSize, PixelSize};
use vibeterm_ui::{Bar, BarLook, Measure, Rect, Tabs};
use vibeterm_wayland::{Can, Margins, SCALE_ONE, Sides, States};

const SHADOW: u32 = 24;
const GRIP: u32 = 8;
const CORNER: f64 = 18.0;
const RADIUS: f32 = 12.0;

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

    pub fn radius(&self) -> f32 {
        if self.is_floating() && self.is_see_through {
            (RADIUS * self.factor()).round()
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

    pub fn bar_look(&self) -> BarLook {
        BarLook {
            can_minimize: self.can.minimize,
            can_maximize: self.can.maximize,
            is_maximized: self.states.is_maximized,
            is_active: self.states.is_active,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub bar: Option<Bar>,
    pub body: Rect,
    pub cells: Rect,
    pub grid: GridSize,
    pub cell: CellSize,
}

impl Layout {
    pub fn of(
        extent: &Extent,
        tabs: &Tabs,
        measure: &Measure,
        cell: CellSize,
        padding: u16,
    ) -> Self {
        let window = extent.window();
        let has_a_bar = !extent.states.is_full_screen || tabs.open().len() > 1;
        let bar = has_a_bar.then(|| Bar::laid_out(tabs, window.width, measure, extent.bar_look()));
        let top = bar.as_ref().map_or(0.0, |bar| bar.whole.height);
        let body = Rect::new(0.0, top, window.width, (window.height - top).max(1.0));
        let padded = body.inset(measure.of(f32::from(padding)));
        let grid = GridSize::fitting(
            PixelSize {
                width: padded.width as u32,
                height: padded.height as u32,
            },
            cell,
        );
        let PixelSize { width, height } = grid.in_pixels(cell);

        Self {
            bar,
            body,
            cells: Rect::new(padded.x, padded.y, width as f32, height as f32),
            grid,
            cell,
        }
    }

    pub fn size_for(grid: GridSize, cell: CellSize, padding: u16, measure: &Measure) -> (u32, u32) {
        let PixelSize { width, height } = grid.in_pixels(cell);
        let around = 2.0 * measure.of(f32::from(padding));

        (
            ((width as f32 + around) / measure.scale).ceil() as u32,
            ((height as f32 + around + Bar::height(measure)) / measure.scale).ceil() as u32,
        )
    }
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use vibeterm_core::{CellSize, GridSize};
    use vibeterm_ui::{Measure, Tabs};
    use vibeterm_wayland::{Can, Sides, States};

    use super::{Extent, Layout, SHADOW};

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
        Measure {
            scale,
            letter_width: 8.0 * scale,
            letter_height: 17.0 * scale,
        }
    }

    #[test]
    fn a_window_asked_to_hold_a_grid_holds_it_at_every_scale() {
        for scale in [120, 150, 180, 210, 240] {
            let measure = measure(scale as f32 / 120.0);
            let (width, height) = Layout::size_for(GridSize::CLASSIC, CELL, 8, &measure);
            let extent = Extent {
                width,
                height,
                ..floating(scale)
            };
            let layout = Layout::of(&extent, &Tabs::with_one(String::new()), &measure, CELL, 8);

            assert_eq!(layout.grid, GridSize::CLASSIC, "{scale}");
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
        assert_eq!(maximized.radius(), 0.0);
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
