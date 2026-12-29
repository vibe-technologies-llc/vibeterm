mod beside;
mod hairline;
mod island;
mod ledger;
mod rail;

use vibeterm_config::Design;
use vibeterm_core::Rgb;

pub use self::island::{draw_island, island_of, leave_island};
use crate::{
    Along, Coming, Entrance, Glider, Icon, Ink, Measure, Moving, Rect, Shape, Sketch, State, Tab,
    TabId, Tabs, Tint, Wear, mixed,
};

const ICON: f32 = 14.0;
const STATE: f32 = 16.0;
const COMES_FROM: f32 = 10.0;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Part {
    Tab(TabId),
    CloseTab(TabId),
    OpenTab,
    Settings,
    Minimize,
    Maximize,
    Close,
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    Settings,
    Search,
    Palette,
    Message,
    Question(Option<TabId>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChromeLook {
    pub can_minimize: bool,
    pub can_maximize: bool,
    pub is_maximized: bool,
    pub is_active: bool,
    pub is_reached: bool,
    pub is_named: bool,
    pub cover: Option<Cover>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Placed {
    id: TabId,
    rect: Rect,
    closing: Option<Rect>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Chrome {
    pub design: Design,
    pub whole: Rect,
    pub body: Rect,
    pub gap: Option<Rect>,
    strip: Rect,
    tabs: Vec<Placed>,
    parts: Vec<(Part, Rect)>,
    held: Option<TabId>,
}

#[derive(Clone, Copy, Debug)]
struct Seen<'a> {
    tabs: &'a Tabs,
    pointed: Option<Part>,
    look: ChromeLook,
    window: Rect,
    chord: &'a str,
    held: Option<TabId>,
}

impl Seen<'_> {
    fn is_focused(&self, tab: &Tab) -> bool {
        self.held.unwrap_or(self.tabs.focused().id) == tab.id
    }

    fn is_pointed(&self, tab: &Tab) -> bool {
        matches!(self.pointed, Some(Part::Tab(id) | Part::CloseTab(id)) if id == tab.id)
    }
}

impl Chrome {
    pub fn laid_out(
        design: Design,
        tabs: &Tabs,
        window: Rect,
        measure: &Measure,
        look: ChromeLook,
    ) -> Self {
        match design {
            Design::Rail => rail::laid_out(tabs, window, measure, look),
            Design::Hairline => hairline::laid_out(tabs, window, measure, look),
            Design::Beside => beside::laid_out(tabs, window, measure, look),
            Design::Ledger => ledger::laid_out(tabs, window, measure, look),
            Design::Island => island::laid_out(tabs, window, measure, look),
        }
    }

    pub fn room_taken(design: Design, terminal: f32, measure: &Measure) -> (f32, f32) {
        match design {
            Design::Rail => (rail::width_beside(terminal, measure), 0.0),
            Design::Hairline => (0.0, measure.of(hairline::HEIGHT)),
            Design::Beside => (0.0, beside::height(measure)),
            Design::Ledger => (0.0, ledger::height(measure)),
            Design::Island => (0.0, measure.of(island::HEIGHT)),
        }
    }

    pub fn part_at(&self, x: f32, y: f32) -> Option<Part> {
        if let Some((part, _)) = self.parts.iter().find(|(_, rect)| rect.holds(x, y)) {
            return Some(*part);
        }

        if !self.whole.holds(x, y) {
            return None;
        }

        let tab = self
            .tabs
            .iter()
            .filter(|_| self.strip.holds(x, y))
            .find(|placed| placed.rect.holds(x, y));

        Some(match tab {
            Some(placed) if placed.closing.is_some_and(|closing| closing.holds(x, y)) => {
                Part::CloseTab(placed.id)
            }

            Some(placed) => Part::Tab(placed.id),
            None => Part::Empty,
        })
    }

    pub fn place_for(&self, tab: TabId, x: f32, y: f32) -> usize {
        let others = || self.tabs.iter().filter(|placed| placed.id != tab);

        others()
            .position(|Placed { rect, .. }| {
                if self.design == Design::Rail {
                    y < rect.y + rect.height / 2.0
                } else {
                    x < rect.x + rect.width / 2.0
                }
            })
            .unwrap_or_else(|| others().count())
    }

    pub fn hold(&mut self, tab: TabId, at: (f32, f32)) {
        let strip = self.strip;
        let is_down = self.design == Design::Rail;

        let Some(placed) = self.tabs.iter_mut().find(|placed| placed.id == tab) else {
            return;
        };
        let rect = placed.rect;

        let (x, y) = if is_down {
            let lowest = (strip.bottom() - rect.height).max(strip.y);

            (rect.x, at.1.clamp(strip.y, lowest).round())
        } else {
            let farthest = (strip.right() - rect.width).max(strip.x);

            (at.0.clamp(strip.x, farthest).round(), rect.y)
        };

        placed.rect = Rect { x, y, ..rect };
        placed.closing = placed
            .closing
            .map(|closing| closing.moved(x - rect.x, y - rect.y));
        self.held = Some(tab);
    }

    fn is_held(&self, placed: &Placed) -> bool {
        self.held == Some(placed.id)
    }

    fn draw_tabs(
        &self,
        seen: &Seen<'_>,
        on: &mut Sketch<'_>,
        lens: impl Fn(&Placed, &mut Sketch<'_>),
        draw: impl Fn(usize, &Tab, &Placed, &mut Sketch<'_>),
    ) {
        let focused = self
            .placed(seen.tabs)
            .find(|(tab, _)| seen.is_focused(tab))
            .map(|(_, placed)| placed);
        let draw_all = |is_held: bool, on: &mut Sketch<'_>| {
            for (place, (tab, placed)) in self.placed(seen.tabs).enumerate() {
                if self.is_held(placed) == is_held {
                    self.carry(placed, on);
                    draw(place, tab, placed, on);
                    on.entered();
                }
            }
        };

        if self.held.is_some() {
            draw_all(false, on);
        }

        if let Some(placed) = focused {
            lens(placed, on);
        }

        draw_all(self.held.is_some(), on);
    }

    fn carry(&self, placed: &Placed, on: &mut Sketch<'_>) {
        let from = if self.design == Design::Rail {
            (0.0, -on.of(COMES_FROM))
        } else {
            (-on.of(COMES_FROM), 0.0)
        };
        let is_held = self.is_held(placed);
        let at = (placed.rect.x, placed.rect.y);

        on.come(Coming {
            is_held,
            ..Coming::from(Entrance::Tab(placed.id), from).at(at)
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

    pub fn draw(
        &self,
        tabs: &Tabs,
        window: Rect,
        pointed: Option<Part>,
        look: ChromeLook,
        chord: &str,
        on: &mut Sketch<'_>,
    ) {
        let seen = Seen {
            tabs,
            pointed,
            look,
            window,
            chord,
            held: self.held,
        };

        match self.design {
            Design::Rail => rail::draw(self, &seen, on),
            Design::Hairline => hairline::draw(self, &seen, on),
            Design::Beside => beside::draw(self, &seen, on),
            Design::Ledger => ledger::draw(self, &seen, on),
            Design::Island => island::draw(self, &seen, on),
        }
    }

    fn placed<'a>(&'a self, tabs: &'a Tabs) -> impl Iterator<Item = (&'a Tab, &'a Placed)> {
        self.tabs.iter().filter_map(|placed| {
            tabs.open()
                .iter()
                .find(|tab| tab.id == placed.id)
                .map(|tab| (tab, placed))
        })
    }

    fn held_last<'a>(&'a self, tabs: &'a Tabs) -> impl Iterator<Item = (&'a Tab, &'a Placed)> {
        let of = move |is_held: bool| {
            self.placed(tabs)
                .filter(move |(_, placed)| self.is_held(placed) == is_held)
        };

        of(false).chain(of(true))
    }

    fn draw_buttons(&self, radius: f32, ground: Rgb, seen: &Seen<'_>, on: &mut Sketch<'_>) {
        for (part, rect) in &self.parts {
            if !matches!(part, Part::Tab(_)) {
                draw_button(*part, *rect, radius, ground, seen, on);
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
    let is_pressed = part == Part::Settings && seen.look.cover == Some(Cover::Settings);

    let (behind, colour) = match (is_pressed, seen.pointed == Some(part), part) {
        (true, ..) => (wear.accent, wear.on_accent),
        (_, true, Part::Close) => (wear.danger, wear.bar),
        (_, true, _) => (wear.lifted, wear.text),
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
    let rect = at.centered(on.of(STATE), on.of(STATE));

    match state {
        State::Working | State::Running(_) => {
            let side = on.of(14.0);

            on.moving(Moving::Orbit {
                rect: rect.centered(side, side),
                tint: Tint::solid(wear.accent_ink),
            });
        }

        State::Waiting => {
            on.fill(rect, wear.warning, on.of(4.0));
            on.middle(rect, "?", Ink::of(wear.ground, wear.warning).small().bold());
        }

        State::Done => on.icon_within(rect, 14.0, Icon::Check, wear.success, behind),
        State::Failed => on.icon_within(rect, 14.0, Icon::Close, wear.danger, behind),
        State::Called => on.dot(rect, 7.0, wear.accent),
        State::Idle => on.dot(rect, 5.0, mixed(behind, wear.faint, 0.6)),
    }
}

fn draw_closing(tab: &Tab, closing: Rect, behind: Rgb, seen: &Seen<'_>, on: &mut Sketch<'_>) {
    let is_pointed = seen.pointed == Some(Part::CloseTab(tab.id));
    let behind = if is_pointed { on.wear.off } else { behind };

    on.glow(
        Part::CloseTab(tab.id),
        closing,
        behind,
        on.of(5.0),
        is_pointed,
    );
    on.icon_within(closing, 11.0, Icon::Close, on.wear.text, behind);
}

fn lens(rect: Rect, radius: f32, along: Along, colour: Rgb, is_held: bool, on: &mut Sketch<'_>) {
    on.moving(Moving::Gliding {
        who: Glider::Lens,
        along,
        rect,
        tint: Tint::solid(colour),
        radius,
        lifted: None,
        is_held,
    });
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

fn sweep(rect: Rect, colour: Rgb, radius: f32, on: &mut Sketch<'_>) {
    on.shapes.push(Shape::Moving(Moving::Sweep {
        rect,
        tint: Tint::solid(colour),
        radius,
    }));
}

#[cfg(test)]
mod tests {
    use vibeterm_config::Design;
    use vibeterm_theme::Catalog;

    use super::{Chrome, ChromeLook, Cover, Part};
    use crate::{Measure, Pane, Rect, Shape, Sketch, Tab, TabId, Tabs, Wear, Working};

    const WINDOW: Rect = Rect::new(0.0, 0.0, 1140.0, 680.0);
    const LOOK: ChromeLook = ChromeLook {
        can_minimize: true,
        can_maximize: true,
        is_maximized: false,
        is_active: true,
        is_reached: true,
        is_named: false,
        cover: None,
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

    fn chrome(design: Design, tabs: &Tabs, window: Rect, look: ChromeLook) -> Chrome {
        Chrome::laid_out(design, tabs, window, &measure(), look)
    }

    fn middle_of(rect: Rect) -> (f32, f32) {
        (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0)
    }

    #[test]
    fn in_every_design_each_part_is_found_where_it_is() {
        for design in Design::ALL {
            let tabs = many(3);
            let chrome = chrome(design, &tabs, WINDOW, LOOK);

            for wanted in [
                Part::OpenTab,
                Part::Settings,
                Part::Minimize,
                Part::Maximize,
                Part::Close,
            ] {
                let (x, y) = middle_of(chrome.part_rect(wanted).unwrap());

                assert_eq!(chrome.part_at(x, y), Some(wanted), "{design:?}");
            }

            for tab in tabs.open() {
                let rect = chrome.tab_rect(tab.id).unwrap();

                assert_eq!(
                    chrome.part_at(rect.x + 3.0, rect.y + rect.height / 2.0),
                    Some(Part::Tab(tab.id)),
                    "{design:?}"
                );
            }

            assert_eq!(chrome.part_at(400.0, 300.0), None, "{design:?}");
        }
    }

    #[test]
    fn in_every_design_there_is_room_to_move_the_window_by() {
        for design in Design::ALL {
            for count in [1, 6, 40] {
                let chrome = chrome(design, &many(count), WINDOW, LOOK);

                let empty = (0..1140)
                    .flat_map(|x| (0..680).step_by(3).map(move |y| (x as f32, y as f32)))
                    .filter(|(x, y)| chrome.part_at(*x, *y) == Some(Part::Empty))
                    .count();

                assert!(empty > 150, "{design:?} with {count}: {empty}");
            }
        }
    }

    #[test]
    fn in_every_design_the_focused_tab_is_in_sight_however_many_there_are() {
        for design in Design::ALL {
            for count in [1, 6, 40] {
                let mut tabs = many(count);

                for _ in 0..count {
                    tabs.focus_the_next();

                    let chrome = chrome(design, &tabs, WINDOW, LOOK);
                    let rect = chrome
                        .tabs
                        .iter()
                        .find(|placed| placed.id == tabs.focused().id)
                        .unwrap()
                        .rect;

                    assert!(
                        rect.x >= chrome.strip.x - 0.5,
                        "{design:?} {count} {rect:?}"
                    );
                    assert!(
                        rect.y >= chrome.strip.y - 0.5,
                        "{design:?} {count} {rect:?}"
                    );
                    assert!(
                        rect.right() <= chrome.strip.right() + 0.5,
                        "{design:?} {count} {rect:?} {:?}",
                        chrome.strip
                    );
                    assert!(
                        rect.bottom() <= chrome.strip.bottom() + 0.5,
                        "{design:?} {count} {rect:?} {:?}",
                        chrome.strip
                    );
                }
            }
        }
    }

    #[test]
    fn in_every_design_a_tab_held_stays_in_the_strip_and_takes_the_place_it_is_over() {
        for design in Design::ALL {
            let mut tabs = many(3);

            let ids: Vec<_> = tabs.open().iter().map(|tab| tab.id).collect();
            let look = ChromeLook {
                is_named: true,
                ..LOOK
            };

            tabs.focus(ids[0]);

            let mut chrome = chrome(design, &tabs, WINDOW, look);

            let (first_x, first_y) = middle_of(chrome.tab_rect(ids[0]).unwrap());
            let last = chrome.tab_rect(ids[2]).unwrap();
            let (last_x, last_y) = (last.right() - 1.0, last.bottom() - 1.0);

            assert_eq!(chrome.place_for(ids[0], first_x, first_y), 0, "{design:?}");
            assert_eq!(chrome.place_for(ids[0], last_x, last_y), 2, "{design:?}");

            chrome.hold(ids[0], (9000.0, 9000.0));

            let held = chrome.tabs[0].rect;

            assert!(held.right() <= chrome.strip.right() + 1.0, "{design:?}");
            assert!(held.bottom() <= chrome.strip.bottom() + 1.0, "{design:?}");
        }
    }

    #[test]
    fn a_compositor_that_cannot_minimize_is_not_asked_to() {
        let look = ChromeLook {
            can_minimize: false,
            ..LOOK
        };

        for design in Design::ALL {
            let chrome = chrome(design, &many(1), WINDOW, look);

            assert_eq!(chrome.part_rect(Part::Minimize), None);
        }
    }

    #[test]
    fn the_terminal_never_lies_under_what_is_always_there() {
        for design in Design::ALL {
            for width in [320.0, 700.0, 1140.0, 2400.0] {
                let window = Rect { width, ..WINDOW };
                let look = ChromeLook {
                    is_reached: false,
                    ..LOOK
                };

                let chrome = chrome(design, &many(4), window, look);
                let shared = chrome.body.shared_with(&chrome.whole);

                assert!(
                    shared.width * shared.height < 1.0 || design == Design::Hairline,
                    "{design:?} {width}"
                );
                assert!(chrome.body.width > 150.0, "{design:?} {width}");
                assert!(chrome.body.right() <= width);
            }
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

        for design in Design::ALL {
            let chrome = Chrome::laid_out(design, &tabs, WINDOW, &measure, LOOK);
            let mut sketch = Sketch::new(&wear, &measure);

            chrome.draw(&tabs, WINDOW, None, LOOK, "ctrl+shift+j", &mut sketch);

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
                "{design:?}: {written:?}"
            );

            if design != Design::Hairline {
                assert!(written.contains(&"?"), "{design:?}: {written:?}");
            }
        }
    }

    #[test]
    fn every_design_draws_every_state_within_the_window() {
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
            let tab = pane_of(&mut tabs, *id);

            tab.working = working;
            tab.says = "Asks to run something with a rather long name".to_owned();
            tab.time = "38s".to_owned();
            tab.pulse = Some([4; crate::PULSES]);
            tab.has_just_called = true;
        }

        for design in Design::ALL {
            for width in [320.0, 700.0, 1140.0] {
                for cover in [
                    None,
                    Some(Cover::Settings),
                    Some(Cover::Search),
                    Some(Cover::Palette),
                    Some(Cover::Message),
                    Some(Cover::Question(Some(ids[2]))),
                    Some(Cover::Question(None)),
                ] {
                    let look = ChromeLook { cover, ..LOOK };
                    let window = Rect { width, ..WINDOW };

                    let chrome = chrome(design, &tabs, window, look);

                    let mut sketch = Sketch::new(&wear, &measure);

                    chrome.draw(
                        &tabs,
                        window,
                        Some(Part::Tab(ids[1])),
                        look,
                        "ctrl+shift+j",
                        &mut sketch,
                    );

                    assert!(!sketch.shapes.is_empty());

                    for shape in &sketch.shapes {
                        if let Shape::Text { x, text, .. } = shape {
                            assert!(
                                *x < width && !text.contains('\n'),
                                "{design:?} {width} {text}"
                            );
                        }
                    }
                }
            }
        }
    }
}
