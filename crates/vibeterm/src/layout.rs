use std::num::NonZeroU16;

use vibeterm_config::{TabStripShown, TabsAt};
use vibeterm_core::{CellSize, GridSize, PixelSize};
use vibeterm_ui::{
    Chrome, ChromeLook, Measure, PaneBar, PaneId, Parted, Rect, Room, Side, Tab, Tabs,
    has_room_to_part, in_cards, one_card,
};
use vibeterm_wayland::{Can, Margins, SCALE_ONE, Sides, States};

const SHADOW: u32 = 24;
const GRIP: u32 = 8;
const CORNER: f64 = 18.0;
pub const EDGE: f32 = 2.0;
const UNDER_A_NAME: f32 = 2.0;
const LEAST_COLUMNS: u16 = 8;
const LEAST_ROWS: u16 = 2;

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

    pub fn logical_radius(&self) -> u32 {
        const RADIUS: u32 = 12;

        if self.is_floating() && self.is_see_through {
            RADIUS
        } else {
            0
        }
    }

    pub fn radius(&self) -> f32 {
        (self.logical_radius() as f32 * self.factor()).round()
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
    pub padding: u16,
    pub has_marks: bool,
    pub has_the_panel: bool,
    pub tab_strip: TabStripShown,
    pub tabs_at: TabsAt,
}

impl Arranged {
    fn has_a_strip_for(&self, tabs: usize, is_full_screen: bool) -> bool {
        let goes_with_one_tab = is_full_screen || self.tab_strip == TabStripShown::Several;

        !goes_with_one_tab || tabs > 1
    }

    fn strip_height(&self, tabs: usize, is_full_screen: bool, measure: &Measure) -> f32 {
        if self.has_a_strip_for(tabs, is_full_screen) {
            Chrome::height(measure)
        } else {
            0.0
        }
    }

    fn margin(&self, measure: &Measure) -> f32 {
        const BESIDE_A_MARK: f32 = 14.0;

        let padding = measure.of(f32::from(self.padding));

        if !self.has_marks {
            return padding;
        }

        padding.max(measure.of(BESIDE_A_MARK))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub pane: PaneId,
    pub body: Rect,
    pub cells: Rect,
    pub grid: GridSize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub chrome: Option<Chrome>,
    pub band: Rect,
    pub room: Room,
    pub window: Rect,
    pub body: Rect,
    pub parted: Parted,
    pub bars: Vec<PaneBar>,
    pub places: Vec<Place>,
    pub margin: f32,
    pub cell: CellSize,
    pub least: (f32, f32),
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
        let is_full_screen = extent.states.is_full_screen;
        let has_settings_aside = look.has_the_settings && !arranged.has_the_panel;

        let tabs_standing = tabs.open().len() + usize::from(has_settings_aside && !is_full_screen);
        let has_tabs_shown = arranged.has_a_strip_for(tabs_standing, is_full_screen);
        let has_chrome = has_tabs_shown || arranged.has_the_panel;

        let look = ChromeLook {
            tabs_at: arranged.tabs_at,
            ..look
        };
        let chrome = has_chrome.then(|| Chrome::laid_out(tabs, window, measure, look));
        let around = chrome.as_ref().map_or(window, |chrome| chrome.body);

        let body = if has_tabs_shown { around } else { window };

        let tab = tabs.focused();
        let least = least_pane(cell, arranged, measure);
        let whole = |rect: Rect| Parted {
            panes: vec![(tab.focused(), rect)],
            dividers: Vec::new(),
        };

        let parted = if !tab.is_split() {
            whole(body)
        } else if tab.is_filled_by_one {
            whole(one_card(body, measure))
        } else {
            in_cards(tab.split(), body, least, measure)
        };

        let margin = arranged.margin(measure);
        let aside = measure.of(EDGE) + margin;
        let bars: Vec<PaneBar> = parted
            .panes
            .iter()
            .filter(|_| tab.is_split())
            .map(|(pane, rect)| PaneBar::over(*pane, *rect, aside, measure))
            .collect();
        let above = bars.first().map(|bar| bar.rect.height);

        let padding = measure.of(f32::from(arranged.padding));
        let top = above.map_or(padding, |_| padding.min(measure.of(UNDER_A_NAME)));

        let place = |(pane, rect): &(PaneId, Rect)| {
            let body = above.map_or(*rect, |above| {
                let edge = measure.of(EDGE);

                Rect::new(
                    rect.x + edge,
                    rect.y + above,
                    (rect.width - 2.0 * edge).max(1.0),
                    (rect.height - above - edge).max(1.0),
                )
            });
            let grid = GridSize::fitting(
                PixelSize {
                    width: (body.width - margin - padding).max(0.0) as u32,
                    height: (body.height - top - padding).max(0.0) as u32,
                },
                cell,
            );
            let PixelSize { width, height } = grid.in_pixels(cell);

            Place {
                pane: *pane,
                body,
                cells: Rect::new(body.x + margin, body.y + top, width as f32, height as f32),
                grid,
            }
        };

        Self {
            places: parted.panes.iter().map(place).collect(),
            room: Room::within(chrome.as_ref(), window, around, arranged.tabs_at),
            band: Chrome::band(window, measure, arranged.tabs_at),
            chrome,
            window,
            body,
            parted,
            bars,
            margin,
            cell,
            least,
        }
    }

    pub fn has_room_beside(&self, pane: PaneId, side: Side, measure: &Measure) -> bool {
        let card = self
            .parted
            .panes
            .iter()
            .find(|(id, _)| *id == pane)
            .map(|(_, rect)| {
                if self.has_cards() {
                    *rect
                } else {
                    one_card(self.body, measure)
                }
            });

        card.is_some_and(|card| has_room_to_part(card, side, self.least, measure))
    }

    pub fn has_cards(&self) -> bool {
        !self.bars.is_empty()
    }

    pub fn place_of(&self, pane: PaneId) -> Option<&Place> {
        self.places.iter().find(|place| place.pane == pane)
    }

    pub fn body_with(
        &self,
        tabs: usize,
        is_full_screen: bool,
        arranged: &Arranged,
        measure: &Measure,
    ) -> Rect {
        if arranged.has_a_strip_for(tabs, is_full_screen) {
            Chrome::body_beside(self.window, measure, arranged.tabs_at)
        } else {
            self.window
        }
    }

    pub fn is_held_over_the_strip(&self, x: f32, y: f32) -> bool {
        self.band.holds(x, y)
    }

    pub fn pane_at(&self, x: f32, y: f32) -> Option<PaneId> {
        self.parted
            .panes
            .iter()
            .find(|(_, rect)| rect.holds(x, y))
            .map(|(pane, _)| *pane)
    }

    pub fn size_for(
        grid: GridSize,
        tabs: usize,
        cell: CellSize,
        arranged: &Arranged,
        measure: &Measure,
    ) -> (u32, u32) {
        let PixelSize { width, height } = grid.in_pixels(cell);
        let padding = measure.of(f32::from(arranged.padding));

        let across = width as f32 + arranged.margin(measure) + padding;
        let down = height as f32 + 2.0 * padding + arranged.strip_height(tabs, false, measure);

        (
            (across / measure.scale).ceil() as u32,
            (down / measure.scale).ceil() as u32,
        )
    }

    pub fn cells_for(
        floating: (u32, u32),
        tabs: usize,
        extent: &Extent,
        cell: CellSize,
        arranged: &Arranged,
        measure: &Measure,
    ) -> GridSize {
        let width = extent.pixels(floating.0) as f32;
        let height = extent.pixels(floating.1) as f32;
        let padding = measure.of(f32::from(arranged.padding));

        let across = width - arranged.margin(measure) - padding;
        let down = height - arranged.strip_height(tabs, false, measure) - 2.0 * padding;

        GridSize::fitting(
            PixelSize {
                width: across.max(0.0) as u32,
                height: down.max(0.0) as u32,
            },
            cell,
        )
    }

    pub fn grids_of(
        &self,
        tab: &Tab,
        within: Rect,
        measure: &Measure,
        arranged: &Arranged,
    ) -> Vec<(PaneId, GridSize)> {
        let padding = measure.of(f32::from(arranged.padding));
        let margin = arranged.margin(measure);

        if !tab.is_split() {
            let grid = GridSize::fitting(
                PixelSize {
                    width: (within.width - margin - padding).max(0.0) as u32,
                    height: (within.height - 2.0 * padding).max(0.0) as u32,
                },
                self.cell,
            );

            return vec![(tab.focused(), grid)];
        }

        let parted = in_cards(tab.split(), within, self.least, measure);
        let filled = tab
            .is_filled_by_one
            .then(|| (tab.focused(), one_card(within, measure)));
        let top = padding.min(measure.of(UNDER_A_NAME));
        let edge = measure.of(EDGE);

        parted
            .panes
            .into_iter()
            .map(|(pane, rect)| {
                let rect = filled
                    .filter(|(focused, _)| *focused == pane)
                    .map_or(rect, |(_, filled)| filled);
                let above = PaneBar::height(measure).min(rect.height);
                let width = (rect.width - 2.0 * edge).max(1.0);

                let height = (rect.height - above - edge).max(1.0);
                let grid = GridSize::fitting(
                    PixelSize {
                        width: (width - margin - padding).max(0.0) as u32,
                        height: (height - top - padding).max(0.0) as u32,
                    },
                    self.cell,
                );

                (pane, grid)
            })
            .collect()
    }
}

fn least_pane(cell: CellSize, arranged: &Arranged, measure: &Measure) -> (f32, f32) {
    let padding = measure.of(f32::from(arranged.padding));
    let top = padding.min(measure.of(UNDER_A_NAME));
    let edge = measure.of(EDGE);

    let text = GridSize {
        columns: NonZeroU16::MIN.saturating_add(LEAST_COLUMNS - 1),
        rows: NonZeroU16::MIN.saturating_add(LEAST_ROWS - 1),
    }
    .in_pixels(cell);

    (
        (text.width as f32 + arranged.margin(measure) + padding + 2.0 * edge).ceil(),
        (text.height as f32 + PaneBar::height(measure) + top + padding + edge).ceil(),
    )
}

#[cfg(test)]
mod tests {
    use std::num::{NonZeroU16, NonZeroU32};

    use vibeterm_config::{TabStripShown, TabsAt};
    use vibeterm_core::{CellSize, GridSize};
    use vibeterm_ui::{ChromeLook, Measure, Pane, Part, Side, Tab, Tabs};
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

            let arranged = Arranged {
                padding: 8,
                has_marks: true,
                has_the_panel: false,
                tab_strip: TabStripShown::Always,
                tabs_at: TabsAt::Top,
            };
            let (width, height) = Layout::size_for(wide, 1, CELL, &arranged, &measure);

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

            assert_eq!(layout.places[0].grid, wide, "at {scale}");
            assert_eq!(
                Layout::cells_for((width, height), 1, &extent, CELL, &arranged, &measure),
                wide,
                "cells_for at {scale}"
            );
        }
    }

    fn arranged_with(tab_strip: TabStripShown, tabs_at: TabsAt) -> Arranged {
        Arranged {
            padding: 8,
            has_marks: true,
            has_the_panel: false,
            tab_strip,
            tabs_at,
        }
    }

    const EVERY_WAY: [(TabStripShown, TabsAt); 4] = [
        (TabStripShown::Always, TabsAt::Top),
        (TabStripShown::Always, TabsAt::Bottom),
        (TabStripShown::Several, TabsAt::Top),
        (TabStripShown::Several, TabsAt::Bottom),
    ];

    fn tabs_of(count: usize) -> Tabs {
        let mut tabs = Tabs::with_one("one".to_owned());

        for _ in 1..count {
            tabs.open_beside_the_focused(Tab::of(Pane::new("more".to_owned())));
        }

        tabs
    }

    fn laid_out_as(extent: &Extent, tabs: &Tabs, arranged: &Arranged, look: ChromeLook) -> Layout {
        Layout::of(extent, tabs, &measure(1.0), CELL, arranged, look)
    }

    #[test]
    fn a_window_asked_to_hold_a_grid_holds_it_wherever_the_strip_is() {
        let measure = measure(1.0);
        let wide = GridSize {
            columns: NonZeroU16::new(100).unwrap(),
            rows: NonZeroU16::new(30).unwrap(),
        };

        for (tab_strip, tabs_at) in EVERY_WAY {
            for count in [1, 3] {
                let arranged = arranged_with(tab_strip, tabs_at);
                let (width, height) = Layout::size_for(wide, count, CELL, &arranged, &measure);

                let extent = Extent {
                    width,
                    height,
                    ..floating(120)
                };

                let layout = laid_out_as(&extent, &tabs_of(count), &arranged, extent.chrome_look());
                let cells =
                    Layout::cells_for((width, height), count, &extent, CELL, &arranged, &measure);

                let shown = tab_strip == TabStripShown::Always || count > 1;

                assert_eq!(
                    layout.places[0].grid, wide,
                    "{tab_strip:?} {tabs_at:?} {count}"
                );
                assert_eq!(cells, wide, "{tab_strip:?} {tabs_at:?} {count}");
                assert_eq!(layout.chrome.is_some(), shown);

                if let Some(chrome) = &layout.chrome {
                    let over = layout.places[0].cells.shared_with(&chrome.whole);

                    assert_eq!(over.width * over.height, 0.0, "{tab_strip:?} {tabs_at:?}");
                    assert_eq!(chrome.whole, layout.band);
                }
            }
        }
    }

    #[test]
    fn a_window_without_a_strip_is_still_held_over_where_it_would_stand() {
        let extent = floating(120);
        let tabs = tabs_of(1);

        for (tabs_at, near, far) in [(TabsAt::Top, 5.0, 495.0), (TabsAt::Bottom, 495.0, 5.0)] {
            let arranged = arranged_with(TabStripShown::Several, tabs_at);

            let layout = laid_out_as(&extent, &tabs, &arranged, extent.chrome_look());

            assert_eq!(layout.chrome, None);
            assert!(layout.is_held_over_the_strip(100.0, near), "{tabs_at:?}");
            assert!(!layout.is_held_over_the_strip(100.0, far), "{tabs_at:?}");
        }
    }

    #[test]
    fn the_settings_count_as_a_tab_and_take_no_room_while_they_are_open() {
        let extent = floating(120);
        let tabs = tabs_of(1);
        let mut arranged = arranged_with(TabStripShown::Several, TabsAt::Top);

        let has_the_settings = ChromeLook {
            has_the_settings: true,
            ..extent.chrome_look()
        };
        let alone = laid_out_as(&extent, &tabs, &arranged, extent.chrome_look());
        let aside = laid_out_as(&extent, &tabs, &arranged, has_the_settings);

        arranged.has_the_panel = true;

        let open = laid_out_as(&extent, &tabs, &arranged, has_the_settings);
        let settings_tab = aside.chrome.as_ref().unwrap();

        assert_eq!(alone.chrome, None);
        assert!(aside.places[0].grid.rows < alone.places[0].grid.rows);
        assert_eq!(open.places, alone.places);
        assert!(open.chrome.is_some());

        let x = (0..800)
            .map(|x| x as f32)
            .find(|x| settings_tab.part_at(*x, 20.0) == Some(Part::SettingsTab));

        assert!(x.is_some());
    }

    #[test]
    fn a_full_screen_window_with_one_tab_has_no_strip_whatever_is_said() {
        let extent = Extent {
            states: States {
                is_full_screen: true,
                ..States::default()
            },
            ..floating(120)
        };

        for (tab_strip, tabs_at) in EVERY_WAY {
            let arranged = arranged_with(tab_strip, tabs_at);

            let one = laid_out_as(&extent, &tabs_of(1), &arranged, extent.chrome_look());
            let two = laid_out_as(&extent, &tabs_of(2), &arranged, extent.chrome_look());

            assert_eq!(one.chrome, None);
            assert!(two.chrome.is_some());
        }
    }

    #[test]
    fn the_settings_leave_the_terminal_its_size() {
        let tabs = Tabs::with_one(String::new());
        let measure = measure(1.0);

        for is_full_screen in [false, true] {
            let extent = Extent {
                states: States {
                    is_full_screen,
                    ..States::default()
                },
                ..floating(120)
            };

            let [without, with] = [false, true].map(|has_the_panel| {
                let arranged = Arranged {
                    padding: 8,
                    has_marks: true,
                    has_the_panel,
                    tab_strip: TabStripShown::Always,
                    tabs_at: TabsAt::Top,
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

            assert_eq!(with.places, without.places);
            assert!(with.chrome.is_some());
            assert_eq!(without.chrome.is_none(), is_full_screen);
        }
    }

    #[test]
    fn panes_side_by_side_share_the_body_and_one_that_fills_the_tab_has_it_all() {
        let measure = measure(1.0);
        let extent = floating(120);
        let mut tabs = Tabs::with_one("left".to_owned());

        let left = tabs.focused().focused();
        let other = Tab::of(Pane::new("right".to_owned()));
        let right = other.focused();

        tabs.focused_mut().join(other, left, Side::Right);

        let arranged = Arranged {
            padding: 8,
            has_marks: true,
            has_the_panel: false,
            tab_strip: TabStripShown::Always,
            tabs_at: TabsAt::Top,
        };
        let mut laid_out = |is_filled: bool| {
            tabs.focused_mut().is_filled_by_one = is_filled;

            Layout::of(
                &extent,
                &tabs,
                &measure,
                CELL,
                &arranged,
                extent.chrome_look(),
            )
        };

        let both = laid_out(false);
        let one = laid_out(true);

        let [a, b] = both.places[..] else {
            panic!("two panes have two places");
        };

        assert_eq!((a.pane, b.pane), (left, right));
        assert!(a.body.right() < b.body.x && b.body.right() < both.body.right());
        assert!(a.body.y > both.body.y && a.cells.bottom() <= a.body.bottom());
        assert!(b.cells.right() <= b.body.right() && b.cells.bottom() <= b.body.bottom());
        assert_eq!(both.pane_at(b.cells.x, b.cells.y), Some(right));
        assert_eq!(both.pane_at(both.body.x + 2.0, both.body.y + 2.0), None);
        assert!(both.has_cards() && one.has_cards());

        assert_eq!(one.places.len(), 1);
        assert_eq!(one.places[0].pane, right);
        assert!(one.places[0].grid.columns > b.grid.columns);
        assert_eq!(one.place_of(left), None);
    }

    #[test]
    fn a_pane_has_room_beside_it_only_for_two_of_the_least_size() {
        let measure = measure(1.0);
        let arranged = Arranged {
            padding: 8,
            has_marks: true,
            has_the_panel: false,
            tab_strip: TabStripShown::Always,
            tabs_at: TabsAt::Top,
        };
        let tabs = Tabs::with_one("one".to_owned());
        let pane = tabs.focused().focused();

        let laid_out = |width: u32, height: u32| {
            let extent = Extent {
                width,
                height,
                ..floating(120)
            };

            Layout::of(
                &extent,
                &tabs,
                &measure,
                CELL,
                &arranged,
                extent.chrome_look(),
            )
        };

        let roomy = laid_out(800, 500);
        let cramped = laid_out(200, 160);

        for side in [Side::Right, Side::Below] {
            assert!(roomy.has_room_beside(pane, side, &measure));
            assert!(!cramped.has_room_beside(pane, side, &measure));
        }
    }

    #[test]
    fn panes_in_a_window_of_any_size_keep_their_bar_and_a_cell() {
        let measure = measure(1.0);
        let arranged = Arranged {
            padding: 8,
            has_marks: true,
            has_the_panel: false,
            tab_strip: TabStripShown::Always,
            tabs_at: TabsAt::Top,
        };
        let mut tabs = Tabs::with_one("left".to_owned());

        let left = tabs.focused().focused();
        let other = Tab::of(Pane::new("right".to_owned()));

        tabs.focused_mut().join(other, left, Side::Below);
        tabs.focused_mut().split_mut().set_share(0, 0.1);

        for height in [500, 320, 260] {
            let extent = Extent {
                height,
                ..floating(120)
            };
            let layout = Layout::of(
                &extent,
                &tabs,
                &measure,
                CELL,
                &arranged,
                extent.chrome_look(),
            );
            let rows: Vec<u16> = layout
                .places
                .iter()
                .map(|place| place.grid.rows.get())
                .collect();
            let told: Vec<u16> = layout
                .grids_of(tabs.focused(), layout.body, &measure, &arranged)
                .iter()
                .map(|(_, grid)| grid.rows.get())
                .collect();

            assert!(rows.iter().all(|rows| *rows >= 2), "{height}: {rows:?}");
            assert_eq!(rows, told);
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
