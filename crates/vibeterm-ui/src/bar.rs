use crate::{Icon, Measure, Rect, Sketch, Tab, TabId, Tabs, Working, wear::mixed};

const HEIGHT: f32 = 40.0;
const INSET: f32 = 6.0;
const WIDEST_TAB: f32 = 240.0;
const NARROWEST_TAB: f32 = 72.0;
const BUTTON: f32 = 28.0;
const GAP: f32 = 4.0;
const ICON: f32 = 14.0;
const LEAST_TO_MOVE_BY: f32 = 60.0;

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
pub struct BarLook {
    pub can_minimize: bool,
    pub can_maximize: bool,
    pub is_maximized: bool,
    pub is_active: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    pub whole: Rect,
    strip: Rect,
    tabs: Vec<(TabId, Rect, Rect)>,
    parts: Vec<(Part, Rect)>,
}

impl Bar {
    pub fn height(measure: &Measure) -> f32 {
        measure
            .of(HEIGHT)
            .max(measure.letter_height + measure.of(2.0 * INSET))
    }

    pub fn laid_out(tabs: &Tabs, width: f32, measure: &Measure, look: BarLook) -> Self {
        let height = Self::height(measure);
        let inset = measure.of(INSET);
        let gap = measure.of(GAP);
        let button = measure.of(BUTTON);
        let from_top = ((height - button) / 2.0).round();

        let mut parts = Vec::new();
        let mut right = width - inset;

        let asked = [
            (Part::Close, true),
            (Part::Maximize, look.can_maximize),
            (Part::Minimize, look.can_minimize),
            (Part::Settings, true),
        ];

        for (part, _) in asked.into_iter().filter(|(_, is_there)| *is_there) {
            right -= button;
            parts.push((part, Rect::new(right, from_top, button, button)));
            right -= gap;
        }

        let count = tabs.open().len() as f32;
        let room = (right - inset - button - measure.of(LEAST_TO_MOVE_BY)).max(button);
        let each = ((room - gap * (count - 1.0)) / count)
            .min(measure.of(WIDEST_TAB))
            .max(measure.of(NARROWEST_TAB))
            .floor();
        let taken = each * count + gap * (count - 1.0);
        let shown = taken.min(room);

        let focused_left = tabs.focused_place() as f32 * (each + gap);
        let scrolled = (focused_left + each - shown).clamp(0.0, (taken - shown).max(0.0));
        let strip = Rect::new(inset, 0.0, shown, height);
        let tab_height = height - 2.0 * inset;
        let close = measure.of(ICON + 6.0);

        let tabs = (0..)
            .zip(tabs.open())
            .map(|(place, tab)| {
                let left = inset + place as f32 * (each + gap) - scrolled;
                let rect = Rect::new(left, inset, each, tab_height);
                let closing = Rect::new(
                    rect.right() - close - gap,
                    ((height - close) / 2.0).round(),
                    close,
                    close,
                );

                (tab.id, rect, closing)
            })
            .collect();

        parts.push((
            Part::OpenTab,
            Rect::new(strip.right() + gap, from_top, button, button),
        ));

        Self {
            whole: Rect::new(0.0, 0.0, width, height),
            strip,
            tabs,
            parts,
        }
    }

    pub fn part_at(&self, x: f32, y: f32) -> Option<Part> {
        if !self.whole.holds(x, y) {
            return None;
        }

        if let Some((part, _)) = self.parts.iter().find(|(_, rect)| rect.holds(x, y)) {
            return Some(*part);
        }

        if self.strip.holds(x, y)
            && let Some((id, _, closing)) = self.tabs.iter().find(|(_, rect, _)| rect.holds(x, y))
        {
            return Some(if closing.holds(x, y) {
                Part::CloseTab(*id)
            } else {
                Part::Tab(*id)
            });
        }

        Some(Part::Empty)
    }

    pub fn place_at(&self, x: f32) -> usize {
        self.tabs
            .iter()
            .position(|(_, rect, _)| x < rect.x + rect.width / 2.0)
            .unwrap_or(self.tabs.len())
    }

    pub fn tab_rect(&self, id: TabId) -> Option<Rect> {
        self.tabs
            .iter()
            .find(|(tab, ..)| *tab == id)
            .map(|(_, rect, _)| *rect)
    }

    pub fn draw(&self, tabs: &Tabs, pointed: Option<Part>, look: BarLook, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let icon_side = on.of(ICON);

        on.fill(self.whole, wear.bar, 0.0);
        on.clip_to(Some(self.strip));

        for (tab, (_, rect, closing)) in tabs.open().iter().zip(&self.tabs) {
            let is_bright = tab.id == tabs.focused().id;

            draw_tab(tab, *rect, *closing, is_bright, pointed, look, on);
        }

        on.clip_to(None);

        for (part, rect) in &self.parts {
            let is_pointed = pointed == Some(*part);
            let is_close = *part == Part::Close;
            let behind = match (is_pointed, is_close) {
                (false, _) => wear.bar,
                (true, false) => wear.lifted,
                (true, true) => wear.danger,
            };
            let icon = match part {
                Part::OpenTab => Icon::Plus,
                Part::Settings => Icon::Settings,
                Part::Minimize => Icon::Minimize,
                Part::Maximize if look.is_maximized => Icon::Restore,
                Part::Maximize => Icon::Maximize,
                _ => Icon::Close,
            };
            let colour = if is_pointed && is_close {
                wear.ground
            } else if look.is_active {
                wear.text
            } else {
                wear.faint
            };

            if is_pointed {
                on.fill(*rect, behind, on.of(7.0));
            }

            on.icon(rect.centered(icon_side, icon_side), icon, colour, behind);
        }
    }
}

fn draw_tab(
    tab: &Tab,
    rect: Rect,
    closing: Rect,
    is_focused: bool,
    pointed: Option<Part>,
    look: BarLook,
    on: &mut Sketch<'_>,
) {
    let wear = *on.wear;
    let is_pointed = matches!(pointed, Some(Part::Tab(id) | Part::CloseTab(id)) if id == tab.id);
    let radius = on.of(8.0);
    let behind = if is_focused {
        wear.raised
    } else if is_pointed {
        mixed(wear.bar, wear.raised, 0.6)
    } else {
        wear.bar
    };

    if behind != wear.bar {
        on.fill(rect, behind, radius);
    }

    let mut left = rect.x + on.of(12.0);
    let mut right = rect.right() - on.of(10.0);

    if is_focused || is_pointed {
        let icon = on.of(ICON - 2.0);

        right = closing.x - on.of(2.0);

        if pointed == Some(Part::CloseTab(tab.id)) {
            on.fill(closing, wear.lifted, on.of(5.0));
        }

        on.icon(
            closing.centered(icon, icon),
            Icon::Close,
            wear.faint,
            behind,
        );
    }

    if tab.is_marked {
        let dot = on.of(7.0);
        let top = (rect.y + (rect.height - dot) / 2.0).round();

        on.fill(Rect::new(left, top, dot, dot), wear.accent, dot / 2.0);
        left += dot + on.of(7.0);
    }

    let colour = if is_focused && look.is_active {
        wear.text
    } else {
        wear.faint
    };

    let room = (right - left).max(0.0);
    let title = on.measure.fitted_at_both_ends(&tab.title, room);

    on.text_within(
        Rect::new(left, rect.y, room, rect.height),
        &title,
        colour,
        behind,
    );
    draw_progress(tab.working, rect, on);
}

fn draw_progress(working: Working, tab: Rect, on: &mut Sketch<'_>) {
    let share = |percent: u8| f32::from(percent) / 100.0;
    let (share, colour, opacity) = match working {
        Working::Not => return,
        Working::Somewhat(percent) => (share(percent), on.wear.accent, 1.0),
        Working::Going => (1.0, on.wear.accent, 0.6),
        Working::Failed => (1.0, on.wear.danger, 1.0),
        Working::Paused(percent) => (share(percent), on.wear.warning, 1.0),
    };
    let thick = on.of(2.0).max(1.0);
    let aside = on.of(8.0);
    let whole = Rect::new(
        tab.x + aside,
        tab.bottom() - thick,
        tab.width - 2.0 * aside,
        thick,
    );
    let done = Rect {
        width: (whole.width * share).round(),
        ..whole
    };

    on.fill(whole, on.wear.line, thick / 2.0);
    on.faded(done, colour, opacity, thick / 2.0);
}

#[cfg(test)]
mod tests {
    use super::{Bar, BarLook, Part};
    use crate::{Measure, Tabs};

    const MEASURE: Measure = Measure {
        scale: 1.0,
        letter_width: 8.0,
        letter_height: 18.0,
    };
    const LOOK: BarLook = BarLook {
        can_minimize: true,
        can_maximize: true,
        is_maximized: false,
        is_active: true,
    };

    fn many(count: usize) -> Tabs {
        let mut tabs = Tabs::with_one("one".to_owned());

        for _ in 1..count {
            tabs.open_beside_the_focused("another".to_owned());
        }

        tabs
    }

    #[test]
    fn every_part_is_found_where_it_is_and_the_rest_moves_the_window() {
        let tabs = many(2);
        let bar = Bar::laid_out(&tabs, 900.0, &MEASURE, LOOK);
        let first = tabs.open()[0].id;
        let (_, rect, closing) = bar.tabs[0];

        assert_eq!(
            bar.part_at(rect.x + 1.0, rect.y + 1.0),
            Some(Part::Tab(first))
        );
        assert_eq!(
            bar.part_at(closing.x + 1.0, closing.y + 1.0),
            Some(Part::CloseTab(first))
        );
        assert_eq!(bar.part_at(899.0, 1.0), Some(Part::Empty));
        assert_eq!(bar.part_at(890.0, 20.0), Some(Part::Close));
        assert_eq!(bar.part_at(600.0, 20.0), Some(Part::Empty));
        assert_eq!(bar.part_at(600.0, 200.0), None);
    }

    #[test]
    fn tabs_shrink_and_then_scroll_with_the_focused_one_in_sight() {
        for count in [1, 4, 40] {
            let mut tabs = many(count);

            for _ in 0..count {
                tabs.focus_the_next();

                let bar = Bar::laid_out(&tabs, 700.0, &MEASURE, LOOK);
                let (_, rect, _) = bar.tabs[tabs.focused_place()];

                assert!(rect.x >= bar.strip.x - 0.5, "{count}: {rect:?}");
                assert!(rect.right() <= bar.strip.right() + 0.5, "{count}: {rect:?}");
                assert!(
                    bar.parts
                        .iter()
                        .all(|(_, part)| part.x >= bar.strip.right())
                );
            }
        }
    }

    #[test]
    fn a_compositor_that_cannot_minimize_is_not_asked_to() {
        let look = BarLook {
            can_minimize: false,
            ..LOOK
        };
        let bar = Bar::laid_out(&many(1), 900.0, &MEASURE, look);

        assert!(bar.parts.iter().all(|(part, _)| *part != Part::Minimize));
    }
}
