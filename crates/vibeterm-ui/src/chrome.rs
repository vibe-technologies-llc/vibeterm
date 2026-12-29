mod beside;
mod hairline;
mod island;
mod ledger;
mod rail;

use vibeterm_config::Design;
use vibeterm_core::Rgb;

pub use self::island::{draw_island, island_of, leave_island};
use crate::{
    Glider, Icon, Ink, Measure, Moving, Rect, Shape, Sketch, State, Tab, TabId, Tabs, Tint, Wear,
    mixed,
};

const ICON: f32 = 14.0;
const STATE: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
}

#[derive(Clone, Copy, Debug)]
struct Seen<'a> {
    tabs: &'a Tabs,
    pointed: Option<Part>,
    look: ChromeLook,
    window: Rect,
    chord: &'a str,
}

impl Seen<'_> {
    fn is_focused(&self, tab: &Tab) -> bool {
        self.tabs.focused().id == tab.id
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

    pub fn place_at(&self, x: f32, y: f32) -> usize {
        self.tabs
            .iter()
            .position(|Placed { rect, .. }| {
                if self.design == Design::Rail {
                    y < rect.y + rect.height / 2.0
                } else {
                    x < rect.x + rect.width / 2.0
                }
            })
            .unwrap_or(self.tabs.len())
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

    if behind != ground {
        on.fill(rect, behind, radius);
    }

    on.icon_within(rect, ICON, icon, colour, behind);
}

fn draw_state(state: State, at: Rect, behind: Rgb, on: &mut Sketch<'_>) {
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

    if is_pointed {
        on.fill(closing, behind, on.of(5.0));
    }

    on.icon_within(closing, 11.0, Icon::Close, on.wear.text, behind);
}

fn lens(rect: Rect, radius: f32, along: crate::Along, colour: Rgb, on: &mut Sketch<'_>) {
    on.gliding(Glider::Lens, along, rect, colour, radius);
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
    use crate::{Measure, Rect, Shape, Sketch, Tabs, Wear, Working};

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

    fn many(count: usize) -> Tabs {
        let mut tabs = Tabs::with_one("one".to_owned());

        for number in 1..count {
            tabs.open_beside_the_focused(format!("another tab, number {number}"));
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

        let building = tabs.open_beside_the_focused("npm run build".to_owned());
        let focused = tabs.open_beside_the_focused("will it fit".to_owned());
        let waiting = tabs.open()[0].id;

        tabs.tab_mut(building).unwrap().working = Working::Somewhat(62);
        tabs.tab_mut(waiting).unwrap().working = Working::Waiting;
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
            let tab = tabs.tab_mut(*id).unwrap();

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
