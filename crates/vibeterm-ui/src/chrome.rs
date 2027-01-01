mod beside;

pub(crate) use beside::draw_name;
use vibeterm_config::{TabStyle, TabsAt};
use vibeterm_core::Rgb;

use crate::{
    Coming, Entrance, Host, Icon, Ink, Measure, Moving, Rect, Size, Sketch, State, Tab, TabId,
    Tabs, Tint, Wear, mixed, mover::FAINT_RING,
};

const ICON: f32 = 14.0;
const STATE: f32 = 16.0;
const RING: f32 = 16.0;
const CROSS: f32 = 11.0;
const CHIP: f32 = 18.0;
const CHIP_ASIDE: f32 = 6.0;
const WIDEST_CHIP: f32 = 120.0;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Part {
    Tab(TabId),
    CloseTab(TabId),
    OpenTab,
    Settings,
    SettingsTab,
    LeaveSettings,
    Minimize,
    Maximize,
    Close,
    Empty,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChromeLook {
    pub can_minimize: bool,
    pub can_maximize: bool,
    pub is_maximized: bool,
    pub is_active: bool,
    pub has_the_settings: bool,
    pub is_in_the_settings: bool,
    pub has_cards: bool,
    pub tells_hosts: bool,
    pub tells_progress: bool,
    pub style: TabStyle,
    pub tabs_at: TabsAt,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Placed {
    id: TabId,
    rect: Rect,
    closing: Option<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SettingsPlaced {
    rect: Rect,
    closing: Option<Rect>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chrome {
    pub whole: Rect,
    pub body: Rect,
    strip: Rect,
    tabs: Vec<Placed>,
    parts: Vec<(Part, Rect)>,
    settings: Option<SettingsPlaced>,
    held: Option<TabId>,
    tabs_at: TabsAt,
}

#[derive(Clone, Copy, Debug)]
struct Seen<'a> {
    tabs: &'a Tabs,
    pointed: Option<Part>,
    look: ChromeLook,
    held: Option<TabId>,
}

impl Seen<'_> {
    fn is_focused(&self, tab: &Tab) -> bool {
        !self.look.is_in_the_settings && self.held.unwrap_or(self.tabs.focused().id) == tab.id
    }

    fn ground(&self, wear: &Wear) -> Rgb {
        if self.look.has_cards {
            wear.floor
        } else {
            wear.ground
        }
    }

    fn ground_at_rest(&self, is_pointed: bool, wear: &Wear) -> Rgb {
        match (self.look.style, is_pointed) {
            (TabStyle::Filled, false) | (TabStyle::Lines, true) => wear.raised,
            (TabStyle::Filled, true) => wear.lifted,
            (TabStyle::Lines, false) => wear.bar,
        }
    }

    fn has_a_ground(&self, is_pointed: bool) -> bool {
        is_pointed || self.look.style == TabStyle::Filled
    }

    fn is_at_the_settings(&self) -> bool {
        matches!(self.pointed, Some(Part::SettingsTab | Part::LeaveSettings))
    }

    fn is_pointed(&self, tab: &Tab) -> bool {
        matches!(self.pointed, Some(Part::Tab(id) | Part::CloseTab(id)) if id == tab.id)
    }
}

impl Chrome {
    pub fn body_beside(window: Rect, measure: &Measure, tabs_at: TabsAt) -> Rect {
        let height = Self::height(measure);
        let y = match tabs_at {
            TabsAt::Top => window.y + height,
            TabsAt::Bottom => window.y,
        };

        Rect {
            y,
            height: (window.height - height).max(1.0),
            ..window
        }
    }

    pub fn laid_out(tabs: &Tabs, window: Rect, measure: &Measure, look: ChromeLook) -> Self {
        beside::laid_out(tabs, window, measure, look)
    }

    pub fn height(measure: &Measure) -> f32 {
        beside::height(measure)
    }

    pub fn band(window: Rect, measure: &Measure, tabs_at: TabsAt) -> Rect {
        let height = Self::height(measure);
        let y = match tabs_at {
            TabsAt::Top => window.y,
            TabsAt::Bottom => window.bottom() - height,
        };

        Rect {
            y,
            height,
            ..window
        }
    }

    pub fn part_at(&self, x: f32, y: f32) -> Option<Part> {
        if let Some((part, _)) = self.parts.iter().find(|(_, rect)| rect.holds(x, y)) {
            return Some(*part);
        }

        if !self.whole.holds(x, y) {
            return None;
        }

        if !self.strip.holds(x, y) {
            return Some(Part::Empty);
        }

        if let Some(settings) = self.settings.filter(|settings| settings.rect.holds(x, y)) {
            let is_closing = settings.closing.is_some_and(|closing| closing.holds(x, y));

            return Some(if is_closing {
                Part::LeaveSettings
            } else {
                Part::SettingsTab
            });
        }

        let tab = self.tabs.iter().find(|placed| placed.rect.holds(x, y));

        Some(match tab {
            Some(placed) if placed.closing.is_some_and(|closing| closing.holds(x, y)) => {
                Part::CloseTab(placed.id)
            }

            Some(placed) => Part::Tab(placed.id),
            None => Part::Empty,
        })
    }

    pub fn place_for(&self, tab: TabId, x: f32) -> usize {
        let others = || self.tabs.iter().filter(|placed| placed.id != tab);

        others()
            .position(|Placed { rect, .. }| x < rect.x + rect.width / 2.0)
            .unwrap_or_else(|| others().count())
    }

    pub fn hold(&mut self, tab: TabId, left: f32) {
        let strip = self.strip;
        let end = self
            .settings
            .map_or(strip.right(), |settings| settings.rect.x.min(strip.right()));

        let Some(placed) = self.tabs.iter_mut().find(|placed| placed.id == tab) else {
            return;
        };
        let rect = placed.rect;
        let farthest = (end - rect.width).max(strip.x);

        let x = left.clamp(strip.x, farthest).round();

        placed.rect = Rect { x, ..rect };
        placed.closing = placed.closing.map(|closing| closing.moved(x - rect.x, 0.0));
        self.held = Some(tab);
    }

    fn is_held(&self, placed: &Placed) -> bool {
        self.held == Some(placed.id)
    }

    fn draw_tabs(
        &self,
        seen: &Seen<'_>,
        on: &mut Sketch<'_>,
        ground: impl Fn(&Tab, &Placed, &mut Sketch<'_>),
        lens: impl Fn(Option<&Placed>, Rect, bool, &mut Sketch<'_>),
        draw: impl Fn(usize, &Tab, &Placed, &mut Sketch<'_>),
    ) {
        let focused = self
            .placed(seen.tabs)
            .find(|(tab, _)| seen.is_focused(tab))
            .map(|(_, placed)| (Some(placed), placed.rect, self.is_held(placed)))
            .or(self.settings.map(|settings| (None, settings.rect, false)));
        let draw_all = |is_held: bool, on: &mut Sketch<'_>| {
            for (place, (tab, placed)) in self.placed(seen.tabs).enumerate() {
                if self.is_held(placed) == is_held {
                    self.carry(Entrance::Tab(tab.id), placed, on);
                    draw(place, tab, placed, on);
                    on.entered();
                }
            }
        };

        for (tab, placed) in self.placed(seen.tabs) {
            self.carry(Entrance::GroundOfATab(tab.id), placed, on);
            ground(tab, placed, on);
            on.entered();
        }

        if self.held.is_some() {
            draw_all(false, on);
        }

        if let Some((placed, rect, is_held)) = focused {
            lens(placed, rect, is_held, on);
        }

        draw_all(self.held.is_some(), on);
    }

    fn carry(&self, who: Entrance, placed: &Placed, on: &mut Sketch<'_>) {
        let is_held = self.is_held(placed);
        let at = (placed.rect.x, placed.rect.y);

        on.come(Coming {
            is_held,
            ..Coming::from(who, (0.0, 0.0))
                .at(at)
                .unfolding(placed.rect.width)
        });
    }

    pub fn tab_rect(&self, id: TabId) -> Option<Rect> {
        self.tabs
            .iter()
            .find(|placed| placed.id == id)
            .map(|placed| placed.rect.shared_with(&self.strip))
    }

    pub fn part_rect(&self, wanted: Part) -> Option<Rect> {
        self.parts
            .iter()
            .find(|(part, _)| *part == wanted)
            .map(|(_, rect)| *rect)
    }

    pub fn draw(&self, tabs: &Tabs, pointed: Option<Part>, look: ChromeLook, on: &mut Sketch<'_>) {
        let seen = Seen {
            tabs,
            pointed,
            look: ChromeLook {
                tabs_at: self.tabs_at,
                ..look
            },
            held: self.held,
        };

        beside::draw(self, &seen, on);
    }

    fn placed<'a>(&'a self, tabs: &'a Tabs) -> impl Iterator<Item = (&'a Tab, &'a Placed)> {
        self.tabs.iter().filter_map(|placed| {
            tabs.open()
                .iter()
                .find(|tab| tab.id == placed.id)
                .map(|tab| (tab, placed))
        })
    }

    fn draw_buttons(&self, radius: f32, ground: Rgb, seen: &Seen<'_>, on: &mut Sketch<'_>) {
        for (part, rect) in &self.parts {
            if *part == Part::OpenTab {
                let at = (rect.x, rect.y);

                on.come(Coming::from(Entrance::OpenTab, (0.0, 0.0)).at(at));
            }

            draw_button(*part, *rect, radius, ground, seen, on);

            if *part == Part::OpenTab {
                on.entered();
            }
        }
    }
}

fn window_parts(look: ChromeLook) -> impl Iterator<Item = Part> {
    [
        (Part::Close, true),
        (Part::Maximize, look.can_maximize),
        (Part::Minimize, look.can_minimize),
    ]
    .into_iter()
    .filter(|(_, is_there)| *is_there)
    .map(|(part, _)| part)
}

fn parts_from_the_right(
    parts: impl Iterator<Item = Part>,
    right: f32,
    top: f32,
    size: (f32, f32),
    gap: f32,
) -> (Vec<(Part, Rect)>, f32) {
    let mut left = right;

    let placed = parts
        .map(|part| {
            let rect = Rect::new(left - size.0, top, size.0, size.1);

            left = rect.x - gap;
            (part, rect)
        })
        .collect();

    (placed, left)
}

fn draw_button(
    part: Part,
    rect: Rect,
    radius: f32,
    ground: Rgb,
    seen: &Seen<'_>,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let (behind, colour) = match (seen.pointed == Some(part), part) {
        (true, Part::Close) => (wear.danger, wear.bar),
        (true, _) => (wear.lifted, wear.text),
        _ => (ground, wear.faint),
    };
    let icon = match part {
        Part::OpenTab => Icon::Plus,
        Part::Settings => Icon::Settings,
        Part::Minimize => Icon::Minimize,
        Part::Maximize if seen.look.is_maximized => Icon::Restore,
        Part::Maximize => Icon::Maximize,
        _ => Icon::Close,
    };

    on.glow(part, rect, behind, radius, behind != ground);
    on.icon_within(rect, ICON, icon, colour, behind);
}

pub(crate) fn draw_state(state: State, at: Rect, behind: Rgb, on: &mut Sketch<'_>) {
    let wear = *on.wear;
    let beside = |side: f32, on: &Sketch<'_>| on.measure.beside_the_name(at, side);

    match state {
        State::Working => {
            let rect = beside(RING, on);

            on.moving(Moving::Orbit {
                rect,
                tint: Tint::solid(wear.accent_ink),
                behind,
            });
        }

        State::Running(percent) => {
            let rect = beside(RING, on);
            let faint = mixed(behind, wear.accent_ink, FAINT_RING);

            on.icon(rect, Icon::RING, faint, behind);
            on.icon(
                rect,
                Icon::share_of_a_ring(percent),
                wear.accent_ink,
                behind,
            );
        }

        State::Waiting => {
            let rect = beside(STATE, on);

            on.fill(rect, wear.warning, on.of(4.0));
            on.middle(rect, "?", Ink::of(wear.ground, wear.warning).small().bold());
        }

        State::Done => on.icon(beside(ICON, on), Icon::Check, wear.success, behind),
        State::Failed => on.icon(beside(ICON, on), Icon::Close, wear.danger, behind),
        State::Called => draw_dot(beside(7.0, on), wear.accent, on),
        State::Idle => draw_dot(beside(5.0, on), mixed(behind, wear.faint, 0.6), on),
    }
}

fn draw_dot(dot: Rect, colour: Rgb, on: &mut Sketch<'_>) {
    on.fill(dot, colour, dot.width / 2.0);
}

pub(crate) fn width_of_a_host(host: &Host, measure: &Measure) -> f32 {
    let width = measure.width_as(Size::Small, true, &host.name) + 2.0 * measure.of(CHIP_ASIDE);

    width.min(measure.of(WIDEST_CHIP)).ceil()
}

pub(crate) fn draw_host(host: &Host, within: Rect, on: &mut Sketch<'_>) -> f32 {
    let colour = on.wear.colour_of_a_host(host.colour);
    let aside = on.of(CHIP_ASIDE);
    let width = width_of_a_host(host, on.measure);

    let chip = Rect { width, ..within }.centered(width, on.of(CHIP).max(on.measure.small.height));
    let text = Rect {
        x: chip.x + aside,
        width: chip.width - 2.0 * aside,
        ..chip
    };

    on.fill(chip, colour, on.of(5.0));
    on.left(
        text,
        &host.name,
        Ink::of(on.wear.ground, colour).small().bold(),
    );
    width
}

fn draw_closing(part: Part, closing: Rect, behind: Rgb, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let is_pointed = seen.pointed == Some(part);
    let behind = if is_pointed { on.wear.off } else { behind };

    on.glow(part, closing, behind, on.of(5.0), is_pointed);
    on.icon(
        on.measure.beside_the_letters(closing, CROSS),
        Icon::Close,
        on.wear.text,
        behind,
    );
}

fn colour_of(state: State, wear: &Wear) -> Rgb {
    match state {
        State::Idle => wear.off,
        State::Working | State::Running(_) => wear.accent_ink,
        State::Called => wear.accent,
        State::Waiting => wear.warning,
        State::Done => wear.success,
        State::Failed => wear.danger,
    }
}

fn scrolled_to_show(focused: (f32, f32), shown: f32, whole: f32) -> f32 {
    let (start, end) = focused;

    (end - shown)
        .max(0.0)
        .min(start)
        .clamp(0.0, (whole - shown).max(0.0))
}

#[cfg(test)]
mod tests {
    use vibeterm_config::{HostColour, TabStyle, TabsAt};
    use vibeterm_theme::Catalog;

    use super::{Chrome, ChromeLook, Part};
    use crate::{
        Host, Icon, Measure, Moving, Name, Pane, Rect, Shape, Sketch, Tab, TabId, Tabs, Wear,
        Working,
    };

    const WINDOW: Rect = Rect::new(0.0, 0.0, 1140.0, 680.0);
    const LOOK: ChromeLook = ChromeLook {
        can_minimize: true,
        can_maximize: true,
        is_maximized: false,
        is_active: true,
        has_the_settings: false,
        is_in_the_settings: false,
        has_cards: false,
        tells_hosts: true,
        tells_progress: true,
        style: TabStyle::Filled,
        tabs_at: TabsAt::Top,
    };

    fn measure() -> Measure {
        Measure::like(1.0, 8.0, 17.0)
    }

    fn tab(title: &str) -> Tab {
        Tab::of(Pane::new(title.to_owned()))
    }

    fn pane_of(tabs: &mut Tabs, id: TabId) -> &mut Pane {
        let tab = tabs.tab_mut(id).unwrap();

        tab.pane_mut(tab.focused()).unwrap()
    }

    fn many(count: usize) -> Tabs {
        let mut tabs = Tabs::with_one("one".to_owned());

        for number in 1..count {
            tabs.open_beside_the_focused(tab(&format!("another tab, number {number}")));
        }

        tabs
    }

    fn chrome(tabs: &Tabs, window: Rect, look: ChromeLook) -> Chrome {
        Chrome::laid_out(tabs, window, &measure(), look)
    }

    fn middle_of(rect: Rect) -> (f32, f32) {
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    #[test]
    fn each_part_is_found_where_it_is() {
        let tabs = many(3);
        let chrome = chrome(&tabs, WINDOW, LOOK);

        for wanted in [
            Part::OpenTab,
            Part::Settings,
            Part::Minimize,
            Part::Maximize,
            Part::Close,
        ] {
            let (x, y) = middle_of(chrome.part_rect(wanted).unwrap());

            assert_eq!(chrome.part_at(x, y), Some(wanted));
        }

        for tab in tabs.open() {
            let rect = chrome.tab_rect(tab.id).unwrap();

            assert_eq!(
                chrome.part_at(rect.x + 3.0, rect.y + rect.height / 2.0),
                Some(Part::Tab(tab.id))
            );
        }

        assert_eq!(chrome.part_at(400.0, 300.0), None);
    }

    #[test]
    fn the_settings_are_a_tab_after_the_last_that_is_left_by_its_end() {
        let tabs = many(3);
        let last = tabs.open()[2].id;
        let look = ChromeLook {
            has_the_settings: true,
            is_in_the_settings: true,
            ..LOOK
        };

        for width in [320.0, 700.0, 1140.0] {
            let chrome = chrome(&tabs, Rect { width, ..WINDOW }, look);
            let settings = chrome.settings.unwrap();
            let (x, y) = middle_of(settings.closing.unwrap());
            let before = chrome.tabs.iter().find(|tab| tab.id == last).unwrap().rect;
            let opens = chrome.part_rect(Part::OpenTab).unwrap();

            assert_eq!(chrome.part_at(x, y), Some(Part::LeaveSettings));
            assert_eq!(
                chrome.part_at(settings.rect.x + 3.0, y),
                Some(Part::SettingsTab)
            );
            assert!((settings.rect.x - before.right()).abs() < 4.0, "{width}");
            assert!((settings.rect.y, settings.rect.height) == (before.y, before.height));
            assert!((0.0..16.0).contains(&(opens.x - settings.rect.right())));
        }

        assert_eq!(chrome(&tabs, WINDOW, LOOK).settings, None);
    }

    #[test]
    fn the_settings_are_in_sight_while_open_and_make_way_like_a_tab_otherwise() {
        let tabs = many(40);
        let look = ChromeLook {
            has_the_settings: true,
            is_in_the_settings: true,
            ..LOOK
        };
        let aside = ChromeLook {
            is_in_the_settings: false,
            ..look
        };

        let open = chrome(&tabs, WINDOW, look);
        let settings = open.settings.unwrap().rect;
        let narrow = chrome(&tabs, WINDOW, aside).settings.unwrap();

        assert!(settings.x >= open.strip.x && settings.right() <= open.strip.right() + 0.5);
        assert!(narrow.rect.width < settings.width);
        assert_eq!(narrow.closing, None);
    }

    #[test]
    fn a_tab_held_never_covers_the_settings() {
        let tabs = many(3);
        let look = ChromeLook {
            has_the_settings: true,
            ..LOOK
        };

        let mut chrome = chrome(&tabs, WINDOW, look);

        chrome.hold(tabs.open()[0].id, 9000.0);

        assert!(chrome.tabs[0].rect.right() <= chrome.settings.unwrap().rect.x);
    }

    #[test]
    fn a_line_parts_tabs_that_are_not_open_and_is_drawn_within_its_tab() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let mut tabs = many(4);

        tabs.focus(tabs.open()[0].id);

        let lines = |look: ChromeLook| -> Vec<f32> {
            let chrome = chrome(&tabs, WINDOW, look);
            let mut sketch = Sketch::new(&wear, &measure);

            chrome.draw(&tabs, None, look, &mut sketch);

            let mut within = None;
            let mut lines = Vec::new();

            for shape in &sketch.shapes {
                match shape {
                    Shape::Moving(Moving::Enter(coming)) => {
                        within = coming.width.map(|width| (coming.at.0, coming.at.0 + width));
                    }

                    Shape::Fill { rect, .. } if rect.width <= 1.0 => {
                        let (left, right) = within.unwrap();

                        assert!(rect.x >= left && rect.right() <= right, "{rect:?}");

                        lines.push(rect.x);
                    }

                    _ => {}
                }
            }

            lines
        };
        let alone = ChromeLook {
            style: TabStyle::Lines,
            ..LOOK
        };
        let aside = ChromeLook {
            has_the_settings: true,
            ..alone
        };
        let open = ChromeLook {
            is_in_the_settings: true,
            ..aside
        };

        assert_eq!(lines(LOOK), [0.0; 0]);
        assert_eq!(lines(alone).len(), 2);
        assert_eq!(lines(aside).len(), 3);
        assert_eq!(lines(open).len(), 3);
    }

    #[test]
    fn there_is_room_to_move_the_window_by() {
        for count in [1, 6, 40] {
            let chrome = chrome(&many(count), WINDOW, LOOK);

            let empty = (0..1140)
                .flat_map(|x| (0..680).step_by(3).map(move |y| (x as f32, y as f32)))
                .filter(|(x, y)| chrome.part_at(*x, *y) == Some(Part::Empty))
                .count();

            assert!(empty > 150, "{count}: {empty}");
        }
    }

    #[test]
    fn the_focused_tab_is_in_sight_however_many_there_are() {
        for count in [1, 6, 40] {
            let mut tabs = many(count);

            for _ in 0..count {
                tabs.focus_the_next();

                let chrome = chrome(&tabs, WINDOW, LOOK);
                let rect = chrome
                    .tabs
                    .iter()
                    .find(|placed| placed.id == tabs.focused().id)
                    .unwrap()
                    .rect;

                assert!(rect.x >= chrome.strip.x - 0.5, "{count} {rect:?}");
                assert!(rect.y >= chrome.strip.y - 0.5, "{count} {rect:?}");
                assert!(
                    rect.right() <= chrome.strip.right() + 0.5,
                    "{count} {rect:?} {:?}",
                    chrome.strip
                );
                assert!(
                    rect.bottom() <= chrome.strip.bottom() + 0.5,
                    "{count} {rect:?} {:?}",
                    chrome.strip
                );
            }
        }
    }

    #[test]
    fn the_focused_tab_can_always_be_closed_by_its_end() {
        for (count, width) in [(1, 1140.0), (3, 1140.0), (40, 1140.0), (6, 320.0)] {
            let mut tabs = Tabs::with_one("~".to_owned());

            for _ in 1..count {
                tabs.open_beside_the_focused(tab("~"));
            }

            let chrome = chrome(&tabs, Rect { width, ..WINDOW }, LOOK);
            let focused = tabs.focused().id;

            let placed = chrome
                .tabs
                .iter()
                .find(|placed| placed.id == focused)
                .unwrap();
            let closing = placed.closing.unwrap();
            let (x, y) = middle_of(closing);

            assert!(closing.x > placed.rect.x + 24.0, "{count} {width}");
            assert_eq!(chrome.part_at(x, y), Some(Part::CloseTab(focused)));
        }
    }

    #[test]
    fn a_tab_stays_where_it_is_whatever_the_others_say_and_whichever_is_open() {
        for (count, width) in [(3, 1140.0), (6, 1140.0), (14, 1140.0)] {
            let mut tabs = many(count);

            let ids: Vec<TabId> = tabs.open().iter().map(|tab| tab.id).collect();
            let window = Rect { width, ..WINDOW };
            let places = |tabs: &Tabs| -> Vec<Rect> {
                let chrome = chrome(tabs, window, LOOK);

                chrome.tabs.iter().map(|placed| placed.rect).collect()
            };

            tabs.focus(ids[1]);

            let before = places(&tabs);

            let first = pane_of(&mut tabs, ids[0]);

            first.name = Name::of("cargo build with a long title", "fish", "here");
            first.working = Working::Somewhat(66);
            first.host = Host::of("box", "me@box");

            assert_eq!(places(&tabs), before, "{count}");

            if before[0].width >= 110.0 {
                tabs.focus(ids[0]);

                assert_eq!(places(&tabs), before, "{count}");
            }
        }

        let alone = chrome(&many(1), WINDOW, LOOK);

        assert_eq!(alone.tabs[0].rect.width, 230.0);
    }

    #[test]
    fn a_tab_held_stays_in_the_strip_and_takes_the_place_it_is_over() {
        let mut tabs = many(3);

        let ids: Vec<_> = tabs.open().iter().map(|tab| tab.id).collect();

        tabs.focus(ids[0]);

        let mut chrome = chrome(&tabs, WINDOW, LOOK);

        let (first, _) = middle_of(chrome.tab_rect(ids[0]).unwrap());
        let last = chrome.tab_rect(ids[2]).unwrap().right() - 1.0;

        assert_eq!(chrome.place_for(ids[0], first), 0);
        assert_eq!(chrome.place_for(ids[0], last), 2);

        chrome.hold(ids[0], 9000.0);

        let held = chrome.tabs[0].rect;

        assert!(held.right() <= chrome.strip.right() + 1.0);
        assert!(held.bottom() <= chrome.strip.bottom() + 1.0);
    }

    #[test]
    fn a_strip_at_the_bottom_holds_every_part_and_none_of_the_terminal() {
        let tabs = many(3);
        let below = ChromeLook {
            tabs_at: TabsAt::Bottom,
            ..LOOK
        };

        let top = chrome(&tabs, WINDOW, LOOK);
        let bottom = chrome(&tabs, WINDOW, below);

        assert_eq!(bottom.whole.bottom(), WINDOW.bottom());
        assert_eq!(bottom.body.y, WINDOW.y);
        assert_eq!(bottom.body.bottom(), bottom.whole.y);
        assert_eq!(bottom.body.height, top.body.height);
        assert_eq!(bottom.part_at(400.0, 300.0), None);
        assert_eq!(bottom.part_at(400.0, 3.0), None);

        for wanted in [
            Part::OpenTab,
            Part::Settings,
            Part::Minimize,
            Part::Maximize,
            Part::Close,
        ] {
            let rect = bottom.part_rect(wanted).unwrap();
            let (x, y) = middle_of(rect);

            assert!(rect.y >= bottom.whole.y && rect.bottom() <= bottom.whole.bottom());
            assert_eq!(bottom.part_at(x, y), Some(wanted));
        }

        for tab in tabs.open() {
            let rect = bottom.tab_rect(tab.id).unwrap();

            assert_eq!(rect.y, bottom.whole.y);
            assert!(rect.bottom() < bottom.whole.bottom());
            assert_eq!(
                bottom.part_at(rect.x + 3.0, rect.y + rect.height / 2.0),
                Some(Part::Tab(tab.id))
            );
        }
    }

    #[test]
    fn a_strip_is_drawn_for_the_edge_it_was_laid_out_at() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let tabs = many(2);
        let below = ChromeLook {
            tabs_at: TabsAt::Bottom,
            ..LOOK
        };

        let chrome = chrome(&tabs, WINDOW, below);
        let mut sketch = Sketch::new(&wear, &measure);

        chrome.draw(&tabs, None, LOOK, &mut sketch);

        assert!(sketch.shapes.iter().any(|shape| matches!(
            shape,
            Shape::Moving(Moving::Joined {
                tabs_at: TabsAt::Bottom,
                ..
            })
        )));
    }

    #[test]
    fn a_compositor_that_cannot_minimize_is_not_asked_to() {
        let look = ChromeLook {
            can_minimize: false,
            ..LOOK
        };

        let chrome = chrome(&many(1), WINDOW, look);

        assert_eq!(chrome.part_rect(Part::Minimize), None);
    }

    #[test]
    fn the_terminal_never_lies_under_what_is_always_there() {
        for width in [320.0, 700.0, 1140.0, 2400.0] {
            let window = Rect { width, ..WINDOW };
            let chrome = chrome(&many(4), window, LOOK);
            let shared = chrome.body.shared_with(&chrome.whole);

            assert!(shared.width * shared.height < 1.0, "{width}");
            assert!(chrome.body.width > 150.0, "{width}");
            assert!(chrome.body.right() <= width);
        }
    }

    #[test]
    fn letters_of_uneven_widths_are_never_cut_where_there_is_room() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = crate::geometry::tests::uneven();
        let mut tabs = Tabs::with_one("claude · api".to_owned());

        let building = tabs.open_beside_the_focused(tab("npm run build"));
        let focused = tabs.open_beside_the_focused(tab("will it fit"));
        let waiting = tabs.open()[0].id;

        pane_of(&mut tabs, building).working = Working::Somewhat(62);
        pane_of(&mut tabs, waiting).working = Working::Waiting;
        tabs.focus(focused);

        let chrome = Chrome::laid_out(&tabs, WINDOW, &measure, LOOK);
        let mut sketch = Sketch::new(&wear, &measure);

        chrome.draw(&tabs, None, LOOK, &mut sketch);

        let written: Vec<&str> = sketch
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();

        assert!(
            written.iter().all(|text| !text.contains('…')),
            "{written:?}"
        );

        assert!(written.contains(&"?"), "{written:?}");
    }

    #[test]
    fn the_tab_looked_at_tells_no_work_that_a_pill_tells_and_every_other_does() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let mut tabs = many(2);

        let ids: Vec<_> = tabs.open().iter().map(|tab| tab.id).collect();

        let mut told = |working: Working, focused: usize, tells_progress: bool| {
            let look = ChromeLook {
                tells_progress,
                ..LOOK
            };

            tabs.focus(ids[focused]);
            pane_of(&mut tabs, ids[0]).working = working;

            let mut sketch = Sketch::new(&wear, &measure);

            chrome(&tabs, WINDOW, look).draw(&tabs, None, look, &mut sketch);

            sketch
                .shapes
                .iter()
                .filter(|shape| {
                    matches!(
                        shape,
                        Shape::Moving(Moving::Orbit { .. })
                            | Shape::Icon {
                                icon: Icon::Arc { .. } | Icon::Close,
                                ..
                            }
                    ) || matches!(shape, Shape::Text { text, .. } if text == "45%" || text == "?")
                })
                .count()
        };

        let nothing = told(Working::Not, 0, true);

        assert_eq!(told(Working::Going, 0, true), nothing);
        assert_eq!(told(Working::Failed, 0, true), nothing);
        assert_eq!(told(Working::Waiting, 0, true), nothing);

        assert_eq!(told(Working::Going, 1, true), nothing + 1);
        assert_eq!(told(Working::Failed, 1, true), nothing + 1);
        assert_eq!(told(Working::Waiting, 1, true), nothing + 1);

        assert_eq!(told(Working::Going, 0, false), nothing + 1);
        assert_eq!(told(Working::Somewhat(45), 0, true), nothing + 3);
        assert_eq!(told(Working::Paused(45), 0, true), nothing + 1);
    }

    #[test]
    fn every_state_is_drawn_within_the_window() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let mut tabs = many(6);

        let ids: Vec<_> = tabs.open().iter().map(|tab| tab.id).collect();
        let states = [
            Working::Going,
            Working::Somewhat(64),
            Working::Failed,
            Working::Waiting,
            Working::Paused(3),
        ];

        for (id, working) in ids.iter().zip(states) {
            pane_of(&mut tabs, *id).working = working;
        }

        for width in [320.0, 700.0, 1140.0] {
            for has_the_settings in [false, true] {
                let look = ChromeLook {
                    has_the_settings,
                    is_in_the_settings: has_the_settings,
                    ..LOOK
                };
                let window = Rect { width, ..WINDOW };

                let chrome = chrome(&tabs, window, look);

                let mut sketch = Sketch::new(&wear, &measure);

                chrome.draw(&tabs, Some(Part::Tab(ids[1])), look, &mut sketch);

                assert!(!sketch.shapes.is_empty());

                for shape in &sketch.shapes {
                    if let Shape::Text { x, text, .. } = shape {
                        assert!(*x < width && !text.contains('\n'), "{width} {text}");
                    }
                }
            }
        }
    }

    #[test]
    fn every_tab_without_the_focus_lies_on_a_ground_where_they_are_filled() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let tabs = many(3);

        for (style, is_in_the_settings, expected) in [
            (TabStyle::Filled, false, 3),
            (TabStyle::Filled, true, 3),
            (TabStyle::Lines, false, 0),
            (TabStyle::Lines, true, 0),
        ] {
            let look = ChromeLook {
                has_the_settings: true,
                is_in_the_settings,
                style,
                ..LOOK
            };
            let chrome = chrome(&tabs, WINDOW, look);
            let mut sketch = Sketch::new(&wear, &measure);

            chrome.draw(&tabs, None, look, &mut sketch);

            let grounds = sketch
                .shapes
                .iter()
                .filter(|shape| {
                    matches!(
                        shape,
                        Shape::Moving(Moving::Glow { tint, is_on: true, .. })
                            if tint.colour == wear.raised
                    )
                })
                .count();

            assert_eq!(grounds, expected, "{style:?} {is_in_the_settings}");
        }

        assert_ne!(wear.raised, wear.bar);
    }

    #[test]
    fn what_marks_the_focused_tab_goes_over_the_grounds_and_under_the_names() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let tabs = many(4);
        let look = ChromeLook {
            has_the_settings: true,
            ..LOOK
        };

        let chrome = chrome(&tabs, WINDOW, look);
        let mut sketch = Sketch::new(&wear, &measure);

        chrome.draw(&tabs, None, look, &mut sketch);

        let places = |is_wanted: fn(&Shape) -> bool| -> Vec<usize> {
            sketch
                .shapes
                .iter()
                .enumerate()
                .filter(|(_, shape)| is_wanted(shape))
                .map(|(place, _)| place)
                .collect()
        };
        let marks = places(|shape| matches!(shape, Shape::Moving(Moving::Joined { .. })));
        let grounds =
            places(|shape| matches!(shape, Shape::Moving(Moving::Glow { is_on: true, .. })));
        let names = places(|shape| matches!(shape, Shape::Text { .. }));

        assert_eq!((marks.len(), grounds.len()), (1, 4));
        assert!(grounds.iter().all(|ground| *ground < marks[0]));
        assert!(names.iter().all(|name| *name > marks[0]));
    }

    #[test]
    fn the_foot_of_the_open_tab_takes_no_bite_out_of_one_pointed_at_between_lines() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let mut tabs = many(3);

        let ids: Vec<TabId> = tabs.open().iter().map(|tab| tab.id).collect();

        tabs.focus(ids[1]);

        let look = ChromeLook {
            has_the_settings: true,
            style: TabStyle::Lines,
            ..LOOK
        };

        for pointed in [Part::Tab(ids[0]), Part::Tab(ids[2]), Part::SettingsTab] {
            let chrome = chrome(&tabs, WINDOW, look);
            let mut sketch = Sketch::new(&wear, &measure);

            chrome.draw(&tabs, Some(pointed), look, &mut sketch);

            let place =
                |is_wanted: fn(&Shape) -> bool| sketch.shapes.iter().position(is_wanted).unwrap();
            let mark = place(|shape| matches!(shape, Shape::Moving(Moving::Joined { .. })));
            let ground =
                place(|shape| matches!(shape, Shape::Moving(Moving::Glow { is_on: true, .. })));

            assert!(ground > mark, "{pointed:?}");
        }
    }

    #[test]
    fn a_tab_on_a_host_says_which_in_its_colour_unless_told_not_to() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let mut tabs = many(2);

        let away = tabs.open()[0].id;
        let pane = pane_of(&mut tabs, away);

        pane.host = Host::of("box", "me@box");
        pane.name = Name::of("ssh me@box", "fish", "here");

        let written = |look: ChromeLook| -> Vec<String> {
            let chrome = Chrome::laid_out(&tabs, WINDOW, &measure, look);
            let mut sketch = Sketch::new(&wear, &measure);

            chrome.draw(&tabs, None, look, &mut sketch);

            sketch
                .shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Text { text, behind, .. } if text == "box" => {
                        assert_eq!(*behind, wear.colour_of_a_host(HostColour::of_a_name("box")));
                        Some(text.clone())
                    }

                    Shape::Text { text, .. } if text.contains("ssh") => Some(text.clone()),
                    _ => None,
                })
                .collect()
        };

        assert_eq!(written(LOOK), ["box", "ssh"]);
        assert_eq!(
            written(ChromeLook {
                tells_hosts: false,
                ..LOOK
            }),
            ["ssh me@box"]
        );
    }

    #[test]
    fn a_tab_typing_in_all_shows_its_sign_only_while_panes_are_seen() {
        let catalog = Catalog::shipped();
        let wear = Wear::of(catalog.theme(vibeterm_theme::DEFAULT).unwrap());
        let measure = measure();
        let mut first = tab("left");

        first.join(tab("right"), first.focused(), crate::Side::Right);

        let mut tabs = Tabs::with(first);
        let signs = |tabs: &Tabs| -> usize {
            let chrome = Chrome::laid_out(tabs, WINDOW, &measure, LOOK);
            let mut sketch = Sketch::new(&wear, &measure);

            chrome.draw(tabs, None, LOOK, &mut sketch);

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

        assert_eq!(signs(&tabs), 0);

        tabs.focused_mut().types_in_all = true;

        assert_eq!(signs(&tabs), 1);

        tabs.focused_mut().is_filled_by_one = true;

        assert_eq!(signs(&tabs), 0);
    }
}
