use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use vibeterm_config::RightClick;
use vibeterm_core::{Key, KeyEvent, Modifiers, Position};
use vibeterm_ui::{Divider, PaneId, PanePart, Panel, Part, ReadingPart, Searched};
use vibeterm_vt::{
    Button, By, Edge, Found, MouseAction, MouseEncoding, MouseEvent, MouseTracking, Point, Scroll,
    reported, typed,
};
use vibeterm_wayland::{
    Clipboard, LINES_A_NOTCH, PIXELS_A_LINE, Pointed, PointerButton, PointerShape, Touched,
};

use super::{
    App,
    carrying::Grip,
    flick::Flick,
    keyboard::ZOOM_STEP,
    touch::{Target, TouchAction},
};
use crate::{
    drawing::with_what_is_out_of_sight,
    layout::Place,
    seeking::{Thing, Wanted},
    shell::Shell,
};

const AGAIN_WITHIN: u32 = 400;
const AGAIN_AS_NEAR_AS: f32 = 5.0;
const MOVES_AFTER: f32 = 4.0;
const REACHES: f32 = 2.0;
const SCROLLS_EVERY: Duration = Duration::from_millis(30);
const STEPS_AFTER: Duration = Duration::from_millis(400);
const STEPS_EVERY: Duration = Duration::from_millis(45);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pull {
    pub pane: PaneId,
    pub pressed: (f32, f32),
    pub is_pulled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct HeldButtons {
    buttons: [Option<Button>; 5],
}

impl HeldButtons {
    const fn of(button: Button) -> Self {
        Self {
            buttons: [Some(button), None, None, None, None],
        }
    }

    fn press(&mut self, button: Button) -> bool {
        if self.buttons.contains(&Some(button)) {
            return false;
        }

        if let Some(slot) = self.buttons.iter_mut().find(|slot| slot.is_none()) {
            *slot = Some(button);
            return true;
        }

        false
    }

    fn release(&mut self, button: Button) -> bool {
        let Some(place) = self.buttons.iter().position(|held| *held == Some(button)) else {
            return false;
        };

        for index in place..self.buttons.len() - 1 {
            self.buttons[index] = self.buttons[index + 1];
        }

        self.buttons[self.buttons.len() - 1] = None;
        true
    }

    const fn first(&self) -> Option<Button> {
        self.buttons[0]
    }

    const fn is_empty(&self) -> bool {
        self.buttons[0].is_none()
    }

    fn iter(&self) -> impl Iterator<Item = Button> {
        self.buttons.into_iter().flatten()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Holding {
    Selecting,
    Told {
        pane: PaneId,
        buttons: HeldButtons,
        last_at: (Position, u32, u32),
    },
    Tab(Grip),
    Pane(Pull),
    Divider(usize),
    Slider,
    Scrollbar,
    Chrome {
        x: f32,
        y: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LetGo {
    Nothing,
    Buttons {
        pane: PaneId,
        buttons: HeldButtons,
        last_at: (Position, u32, u32),
    },
    Pane,
    Slider,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    at: u32,
    x: f32,
    y: f32,
    count: u32,
}

#[derive(Debug, Default)]
pub(super) struct Pointer {
    surface: Option<(f64, f64)>,
    pub x: f32,
    pub y: f32,
    holding: Option<Holding>,
    last: Option<Press>,
    told_at: Option<(Position, u32, u32)>,
    unscrolled: (f64, f64),
    flick: Flick,
    pub over_the_chrome: Option<Part>,
    pub over_a_pane: Option<PanePart>,
    over_a_divider: Option<Divider>,
    pub is_at_the_chrome: bool,
    pub is_at_the_scrollbar: bool,
    pub over_what_is_read: Option<ReadingPart>,
    pub link: Option<Thing>,
    sought: Option<Found>,
    may_move_the_cursor: bool,
    pub is_hidden: bool,
    pub scrolls_at: Option<Instant>,
    pub steps_at: Option<Instant>,
}

impl Pointer {
    pub fn hold(&mut self, grip: Grip) {
        self.holding = Some(Holding::Tab(grip));
    }

    pub fn pull(&mut self, pull: Pull) {
        self.holding = Some(Holding::Pane(pull));
    }

    pub fn pulled_pane(&self) -> Option<Pull> {
        match self.holding {
            Some(Holding::Pane(pull)) if pull.is_pulled => Some(pull),
            _ => None,
        }
    }

    pub fn is_pulling_a_divider(&self) -> bool {
        matches!(self.holding, Some(Holding::Divider(_)))
    }

    pub fn divider(&self) -> Option<usize> {
        match self.holding {
            Some(Holding::Divider(place)) => Some(place),
            _ => self.over_a_divider.map(|divider| divider.place),
        }
    }

    pub fn pulled(&self) -> Option<Grip> {
        match self.holding {
            Some(Holding::Tab(grip)) if grip.is_pulled => Some(grip),
            _ => None,
        }
    }

    pub fn forget(&mut self) {
        self.holding = None;
        self.link = None;
        self.sought = None;
        self.told_at = None;
        self.scrolls_at = None;
        self.steps_at = None;
        self.may_move_the_cursor = false;
        self.unscrolled = (0.0, 0.0);
    }

    fn let_go(&mut self) -> Option<LetGo> {
        let holding = self.holding.take()?;

        match holding {
            Holding::Selecting => {
                self.scrolls_at = None;
                self.may_move_the_cursor = false;
                Some(LetGo::Nothing)
            }

            Holding::Told {
                pane,
                buttons,
                last_at,
            } => {
                self.told_at = None;
                Some(LetGo::Buttons {
                    pane,
                    buttons,
                    last_at,
                })
            }

            Holding::Tab(_) | Holding::Divider(_) | Holding::Scrollbar | Holding::Chrome { .. } => {
                Some(LetGo::Nothing)
            }

            Holding::Pane(_) => Some(LetGo::Pane),

            Holding::Slider => {
                self.steps_at = None;
                Some(LetGo::Slider)
            }
        }
    }
}

impl App {
    pub(super) fn take_pointer(&mut self, pointed: Pointed) {
        match pointed {
            Pointed::Moved { x, y } => self.move_pointer(x, y),
            Pointed::Pressed { button, at } => self.press(button, at),
            Pointed::Released { button } => self.release(button),

            Pointed::Scrolled {
                across,
                down,
                is_smooth,
            } => self.wheel(across, down, is_smooth),

            Pointed::Lifted => self.let_go_of_the_scroll(),

            Pointed::Left => {
                self.let_go_of_what_is_held();
                self.clear_hover();
            }
        }
    }

    pub(super) fn take_touch(&mut self, touched: Touched) {
        let now = Instant::now();
        let target = match touched {
            Touched::Down { x, y, .. } => self.touch_target(x, y),
            _ => Target::Surface,
        };

        let actions = self.touches.take(touched, now, |_, _| target);

        for action in actions {
            self.do_touch(action);
        }
    }

    pub(super) fn hold_touch(&mut self, now: Instant) {
        if let Some(action) = self.touches.tick(now) {
            self.do_touch(action);
        }
    }

    fn touch_target(&mut self, x: f64, y: f64) -> Target {
        if self.extent.edges_at(x, y).is_some() {
            return Target::Grip;
        }

        if self.is_covered() {
            return Target::Surface;
        }

        let (px, py) = self.extent.within(x, y);

        if let Some(part) = self
            .layout
            .chrome
            .as_ref()
            .and_then(|chrome| chrome.part_at(px, py))
        {
            return if matches!(part, Part::Tab(_) | Part::Empty) {
                Target::Grip
            } else {
                Target::Surface
            };
        }

        if let Some(is_a_slider) =
            self.with_the_panel(|panel, around| panel.is_a_slider_at(px, py, around))
        {
            return if is_a_slider {
                Target::Grip
            } else {
                Target::Surface
            };
        }

        let reach = REACHES * self.measure.scale;
        let is_divider = self
            .layout
            .parted
            .dividers
            .iter()
            .any(|divider| divider.is_at(px, py, reach));

        if is_divider {
            return Target::Grip;
        }

        let is_pane_bar = self
            .layout
            .bars
            .iter()
            .find_map(|bar| bar.part_at(px, py))
            .is_some_and(|part| matches!(part, PanePart::Bar(_)));

        if is_pane_bar {
            return Target::Grip;
        }

        let is_scrollbar = self
            .layout
            .pane_at(px, py)
            .and_then(|pane| self.layout.place_of(pane))
            .is_some_and(|place| self.scrollbar(place).is_at(px, py));

        if is_scrollbar {
            return Target::Grip;
        }

        Target::Surface
    }

    fn do_touch(&mut self, action: TouchAction) {
        match action {
            TouchAction::Halt { x, y } => {
                self.halt_what_coasts();

                if self.held.has(Modifiers::CONTROL) {
                    self.place_touch(x, y);
                    self.look_for_a_link();
                }
            }

            TouchAction::Tap { x, y, at, count } => {
                self.place_touch(x, y);
                self.press_with(PointerButton::Left, at, Some(count), false);
                self.release(PointerButton::Left);
                self.clear_hover();
            }

            TouchAction::Scroll { x, y, dx, dy } => {
                self.place_touch(x, y);
                self.wheel(-dx / PIXELS_A_LINE, -dy / PIXELS_A_LINE, true);
            }

            TouchAction::ScrollEnd => {
                self.let_go_of_the_scroll();
                self.clear_hover();
            }

            TouchAction::BeginSelect { x, y } => {
                self.place_touch(x, y);

                if self.is_covered()
                    || self.panel.is_some()
                    || self
                        .layout
                        .pane_at(self.pointer.x, self.pointer.y)
                        .is_none()
                {
                    return;
                }

                self.focus_pane(self.aimed());

                if let Some(shell) = self.shell() {
                    let at = self.point_under();

                    shell.terminal().select(By::Word, at);
                    self.pointer.holding = Some(Holding::Selecting);
                    self.pointer.may_move_the_cursor = false;
                    self.stage.touched(shell.pane);
                }
            }

            TouchAction::ExtendSelect { x, y } => {
                self.place_touch(x, y);

                if self.pointer.holding == Some(Holding::Selecting) {
                    self.select_to_the_pointer();
                    self.scroll_later();
                }
            }

            TouchAction::EndSelect => {
                self.release(PointerButton::Left);
                self.clear_hover();
            }

            TouchAction::DragStart { x, y, at } => {
                self.place_touch(x, y);
                self.press_with(PointerButton::Left, at, Some(1), false);
            }

            TouchAction::DragMove { x, y } => {
                self.move_pointer_with(x, y, false);
            }

            TouchAction::DragEnd => {
                self.release(PointerButton::Left);
                self.clear_hover();
            }

            TouchAction::Cancel | TouchAction::CancelSelect | TouchAction::CancelDrag => {
                self.let_go_of_what_is_held();
                self.clear_hover();
            }
        }
    }

    fn place_touch(&mut self, x: f64, y: f64) {
        let (inner_x, inner_y) = self.extent.within(x, y);

        self.pointer.surface = Some((x, y));
        self.pointer.x = inner_x;
        self.pointer.y = inner_y;
    }

    fn clear_hover(&mut self) {
        self.pointer.surface = None;
        self.pointer.link = None;
        self.pointer.sought = None;
        self.pointer.over_the_chrome = None;
        self.pointer.over_a_pane = None;
        self.pointer.over_a_divider = None;
        self.pointer.is_at_the_chrome = false;
        self.pointer.is_at_the_scrollbar = false;
        self.pointer.over_what_is_read = None;
        self.is_stale = true;
        self.point_at_the_panel();
    }

    fn move_pointer(&mut self, x: f64, y: f64) {
        self.move_pointer_with(x, y, true);
    }

    fn move_pointer_with(&mut self, x: f64, y: f64, shows_pointer: bool) {
        let (inner_x, inner_y) = self.extent.within(x, y);

        self.pointer.surface = Some((x, y));

        if shows_pointer {
            self.pointer.is_hidden = false;
        }

        self.pointer.x = inner_x;
        self.pointer.y = inner_y;

        match self.pointer.holding {
            Some(Holding::Selecting) => {
                self.select_to_the_pointer();
                self.scroll_later();
            }

            Some(Holding::Told { .. }) => self.tell_of_a_move(),

            Some(Holding::Tab(grip)) => self.pull(grip),
            Some(Holding::Pane(pull)) => self.pull_the_pane(pull),
            Some(Holding::Divider(place)) => self.pull_the_divider(place),

            Some(Holding::Slider) => {
                let asked = self.with_the_panel(|panel, around| panel.slid(inner_x, around));

                self.do_what_is_asked(asked.unwrap_or_default());
            }

            Some(Holding::Scrollbar) => self.scroll_to_the_pointer(),

            Some(Holding::Chrome { x, y }) => {
                if (inner_x - x).hypot(inner_y - y) > MOVES_AFTER * self.measure.scale {
                    self.pointer.holding = None;
                    self.window.start_moving();
                }
            }

            None if self.palette.is_some() || self.menu.is_some() => {}

            None => {
                if shows_pointer {
                    self.follow_the_pointer();
                }

                self.tell_of_a_move();
                self.look_for_a_link();
            }
        }

        self.look_at_the_chrome();
        self.point_at_the_panel();
        self.point_at_the_palette();
        self.point_at_the_menu();

        if shows_pointer {
            self.point();
        }
    }

    fn follow_the_pointer(&mut self) {
        if !self.dress.config.terminal.focus_follows_mouse
            || !self.is_within()
            || self.pointer.holding.is_some()
            || self.carrying.is_some()
            || self.guest.is_some()
            || self.drops_on.is_some()
            || self.is_covered()
            || self.panel.is_some()
            || self.search.is_some()
            || self.rename.is_some()
            || self.labels.is_some()
            || self
                .open
                .get(&self.focused_pane())
                .is_some_and(|open| open.secret.is_some())
        {
            return;
        }

        let Some(pane) = self.layout.pane_at(self.pointer.x, self.pointer.y) else {
            return;
        };

        if pane != self.focused_pane() && self.tabs.tab_of(pane) == Some(self.tabs.focused().id) {
            self.focus_pane(pane);
        }
    }

    pub(super) fn look_at_the_chrome(&mut self) {
        let over = if self.is_covered() || self.rename.is_some() {
            None
        } else {
            self.part_under()
        };
        let is_at_the_chrome = self.is_within()
            && self
                .layout
                .chrome
                .as_ref()
                .is_some_and(|chrome| chrome.whole.holds(self.pointer.x, self.pointer.y))
            || matches!(self.pointer.holding, Some(Holding::Tab(_)));
        let over_a_pane = Some(())
            .filter(|()| self.is_over_the_panes())
            .and_then(|()| self.part_of_a_pane_under());
        let over_a_divider = Some(())
            .filter(|()| self.is_over_the_panes())
            .and_then(|()| self.divider_under());
        let is_at_the_scrollbar = self.pointer.holding == Some(Holding::Scrollbar)
            || self.is_within() && self.pointer.holding.is_none() && self.is_at_a_scrollbar();

        let over_what_is_read = Some(())
            .filter(|()| self.is_over_the_panes() && !is_at_the_scrollbar)
            .and_then(|()| self.what_is_read_under());

        self.is_stale |= over != self.pointer.over_the_chrome
            || over_what_is_read != self.pointer.over_what_is_read
            || over_a_pane != self.pointer.over_a_pane
            || over_a_divider != self.pointer.over_a_divider
            || is_at_the_scrollbar != self.pointer.is_at_the_scrollbar;
        self.pointer.over_the_chrome = over;
        self.pointer.over_a_pane = over_a_pane;
        self.pointer.over_a_divider = over_a_divider;
        self.pointer.is_at_the_chrome = is_at_the_chrome;
        self.pointer.is_at_the_scrollbar = is_at_the_scrollbar;
        self.pointer.over_what_is_read = over_what_is_read;
    }

    fn what_is_read_under(&self) -> Option<ReadingPart> {
        let place = self.place_aimed_at();
        let reading = self.reading(&place);

        let (command, new_lines) = {
            let shell = self.shell_aimed_at()?;
            let terminal = shell.terminal();

            if !terminal.is_scrolled_back() {
                return None;
            }

            let command = reading
                .shows_the_command
                .then(|| terminal.command_out_of_sight())
                .flatten();

            (command, terminal.new_lines_below())
        };

        with_what_is_out_of_sight(command.as_ref(), new_lines, |out| {
            reading.part_at((self.pointer.x, self.pointer.y), out, &self.measure)
        })
    }

    fn press_what_is_read(&mut self, part: ReadingPart) {
        let Some(shell) = self.shell_aimed_at() else {
            return;
        };

        self.focus_pane(shell.pane);

        let mut terminal = shell.terminal();

        match part {
            ReadingPart::NewLines => terminal.scroll(Scroll::ToTheBottom),

            ReadingPart::Command => {
                if let Some(command) = terminal.command_out_of_sight() {
                    terminal.go_to_the_line(command.begins);
                }
            }
        }

        drop(terminal);
        self.stage.touched(shell.pane);
        self.look_at_the_chrome();
        self.point();
    }

    fn is_covered(&self) -> bool {
        self.question.is_some() || self.palette.is_some() || self.menu.is_some()
    }

    fn is_over_the_panes(&self) -> bool {
        self.is_within()
            && !self.is_covered()
            && self.pointer.holding.is_none()
            && self.panel.is_none()
            && self.layout.body.holds(self.pointer.x, self.pointer.y)
    }

    fn divider_under(&self) -> Option<Divider> {
        let reach = REACHES * self.measure.scale;
        let (x, y) = (self.pointer.x, self.pointer.y);

        self.layout
            .parted
            .dividers
            .iter()
            .copied()
            .find(|divider| divider.is_at(x, y, reach))
    }

    fn pull_the_divider(&mut self, place: usize) {
        let (x, y) = (self.pointer.x, self.pointer.y);

        let share = self
            .layout
            .parted
            .dividers
            .get(place)
            .and_then(|divider| divider.held(divider.share_at(x, y)));

        if let Some(share) = share {
            self.tabs.focused_mut().split_mut().set_share(place, share);
            self.is_stale = true;
            self.record_dirty = true;
        }
    }

    pub(super) fn aimed(&self) -> PaneId {
        match self.pointer.holding {
            Some(Holding::Told { pane, .. }) => pane,
            Some(Holding::Selecting | Holding::Scrollbar) => self.focused_pane(),
            _ => self
                .layout
                .pane_at(self.pointer.x, self.pointer.y)
                .unwrap_or_else(|| self.focused_pane()),
        }
    }

    fn place_of_pane(&self, pane: PaneId) -> Place {
        self.layout
            .place_of(pane)
            .copied()
            .unwrap_or(self.layout.places[0])
    }

    fn place_aimed_at(&self) -> Place {
        self.place_of_pane(self.aimed())
    }

    fn shell_aimed_at(&self) -> Option<Arc<Shell>> {
        self.open
            .get(&self.aimed())
            .map(|open| Arc::clone(&open.shell))
    }

    fn is_at_a_scrollbar(&self) -> bool {
        self.scrollbar(&self.place_aimed_at())
            .is_at(self.pointer.x, self.pointer.y)
    }

    fn point_at_the_panel(&mut self) {
        let at = (self.is_within() && self.pointer.over_the_chrome.is_none())
            .then_some((self.pointer.x, self.pointer.y));

        if self.with_the_panel(|panel, around| panel.point(at, around)) == Some(true) {
            self.is_stale = true;
        }
    }

    fn is_within(&self) -> bool {
        self.pointer
            .surface
            .is_some_and(|(x, y)| self.extent.edges_at(x, y).is_none())
    }

    fn scroll_to_the_pointer(&mut self) {
        let Some(shell) = self.shell() else {
            return;
        };
        let kept = shell.terminal().lines_kept();
        let place = self.place_aimed_at();
        let rows = usize::from(place.grid.rows.get());

        let above = self
            .scrollbar(&place)
            .lines_above_at(self.pointer.y, kept, rows);

        self.scroll(Scroll::To(above));
    }

    fn part_under(&self) -> Option<Part> {
        if !self.is_within() {
            return None;
        }

        self.layout
            .chrome
            .as_ref()?
            .part_at(self.pointer.x, self.pointer.y)
            .filter(|part| *part != Part::Empty)
    }

    pub(super) fn point(&mut self) {
        let shape = self.pointer_shape();

        self.window.point_with(shape);
    }

    fn pointer_shape(&self) -> PointerShape {
        let Some((x, y)) = self.pointer.surface else {
            return if self.pointer.is_hidden {
                PointerShape::Hidden
            } else {
                PointerShape::Arrow
            };
        };
        let Pointer { x: px, y: py, .. } = self.pointer;

        if let Some(sides) = self.extent.edges_at(x, y) {
            return PointerShape::Resize(sides);
        }

        if let Some(panel) = &self.panel {
            if panel.is_over_a_control() {
                return PointerShape::Hand;
            }

            if panel.is_over_what_is_typed() {
                return PointerShape::Text;
            }

            if panel.holds(px, py, &self.around()) {
                return PointerShape::Arrow;
            }
        }

        if let Some(rename) = &self.rename {
            let room = self.room_to_rename_in(rename.tab);

            if rename.field_holds(px, py, &room, &self.measure) {
                return PointerShape::Text;
            }

            return PointerShape::Arrow;
        }

        let is_over_the_search = self.search.as_ref().is_some_and(|search| {
            search
                .part_at(px, py, &self.layout.room, &self.measure)
                .is_some()
        });

        if self.pointer.pulled_pane().is_some() {
            return PointerShape::named("grabbing").unwrap_or_default();
        }

        if let Some(is_across) = self.divider_pointed_at() {
            let name = if is_across {
                "col-resize"
            } else {
                "row-resize"
            };

            return PointerShape::named(name).unwrap_or_default();
        }

        if self.is_covered()
            || self.pointer.over_a_pane.is_some()
            || is_over_the_search
            || self.pointer.is_at_the_chrome
            || self.pointer.over_the_chrome.is_some()
            || self.pointer.is_at_the_scrollbar
            || self.layout.pane_at(px, py).is_none()
        {
            return PointerShape::Arrow;
        }

        let Some(open) = self.open.get(&self.aimed()) else {
            return PointerShape::Arrow;
        };

        if self.pointer.is_hidden {
            return PointerShape::Hidden;
        }

        if self.pointer.link.is_some() || self.pointer.over_what_is_read.is_some() {
            return PointerShape::Hand;
        }

        open.pointer.unwrap_or_else(|| {
            if self.is_told_to_programs(&open.shell) {
                PointerShape::Arrow
            } else {
                PointerShape::Text
            }
        })
    }

    fn divider_pointed_at(&self) -> Option<bool> {
        let place = self.pointer.divider()?;

        self.layout
            .parted
            .dividers
            .get(place)
            .map(|divider| divider.is_across)
    }

    fn is_told_to_programs(&self, shell: &Shell) -> bool {
        !self.held.has(Modifiers::SHIFT) && shell.terminal().modes().mouse != MouseTracking::Off
    }

    fn press(&mut self, button: PointerButton, at: u32) {
        self.press_with(button, at, None, true);
    }

    fn press_with(
        &mut self,
        button: PointerButton,
        at: u32,
        count: Option<u32>,
        shows_pointer: bool,
    ) {
        let Some((x, y)) = self.pointer.surface else {
            return;
        };
        let (px, py) = (self.pointer.x, self.pointer.y);
        let count = count.unwrap_or_else(|| self.count(button, at));

        if shows_pointer {
            self.pointer.is_hidden = false;
        }

        self.stop_waiting();
        self.halt_what_coasts();

        if button == PointerButton::Left
            && let Some(sides) = self.extent.edges_at(x, y)
        {
            self.window.start_resizing(sides);
            return;
        }

        if let Some(question) = &self.question {
            let answer = question.answer_at(px, py, &self.room_to_ask_in(), &self.measure);

            self.take_answer(answer);
            return;
        }

        if let Some(rename) = &self.rename {
            let room = self.room_to_rename_in(rename.tab);

            if !rename.holds(px, py, &room, &self.measure) {
                self.leave_the_naming();
            }

            return;
        }

        if self.press_the_menu(button) {
            return;
        }

        if self.labels.take().is_some() {
            self.is_stale = true;
        }

        if self.press_the_palette() || self.press_the_panel(button) {
            return;
        }

        let part = self
            .layout
            .chrome
            .as_ref()
            .and_then(|chrome| chrome.part_at(px, py));

        if let Some(part) = part {
            self.press_the_chrome(part, button, count);
            return;
        }

        let searched = self
            .search
            .as_ref()
            .and_then(|search| search.part_at(px, py, &self.layout.room, &self.measure));

        if let Some(searched) = searched {
            if searched != Searched::Nothing {
                self.search_on(searched);
            }

            return;
        }

        if self.press_what_parts_the_panes(button, count) {
            return;
        }

        if self.layout.pane_at(px, py).is_none() {
            return;
        }

        self.look_at_the_chrome();

        if button == PointerButton::Left
            && let Some(part) = self.pointer.over_what_is_read
        {
            self.press_what_is_read(part);
            return;
        }

        let aimed = self.aimed();

        self.pointer.may_move_the_cursor = aimed == self.focused_pane();
        self.focus_pane(aimed);
        self.look_for_a_link();

        if button == PointerButton::Left && self.is_at_a_scrollbar() {
            self.pointer.holding = Some(Holding::Scrollbar);
            self.scroll_to_the_pointer();
            return;
        }

        self.press_the_screen(button, count);
    }

    fn press_what_parts_the_panes(&mut self, button: PointerButton, count: u32) -> bool {
        if let Some(divider) = self.divider_under() {
            if button == PointerButton::Left {
                self.pointer.holding = Some(Holding::Divider(divider.place));

                if count == 2 {
                    self.even_the_panes_out();
                }
            }

            return true;
        }

        let Some(part) = self.part_of_a_pane_under() else {
            return false;
        };

        match (part, button) {
            (PanePart::Close(pane), PointerButton::Left)
            | (
                PanePart::Bar(pane) | PanePart::Fill(pane) | PanePart::Close(pane),
                PointerButton::Middle,
            ) => self.ask_to_close_the_pane(pane),

            (PanePart::Fill(pane), PointerButton::Left) => {
                self.focus_pane(pane);
                self.fill_the_tab();
            }

            (PanePart::Bar(pane), PointerButton::Left) => {
                self.focus_pane(pane);

                if count == 2 {
                    self.fill_the_tab();
                } else {
                    self.pointer.holding = Some(Holding::Pane(Pull {
                        pane,
                        pressed: (self.pointer.x, self.pointer.y),
                        is_pulled: false,
                    }));
                }
            }

            (_, PointerButton::Right) => {
                self.focus_pane(part.pane());
                self.open_the_menu_of_the_pane();
            }

            _ => {}
        }

        true
    }

    fn press_the_panel(&mut self, button: PointerButton) -> bool {
        let (x, y) = (self.pointer.x, self.pointer.y);

        let is_on_the_panel = self
            .panel
            .as_ref()
            .is_some_and(|panel| panel.holds(x, y, &self.around()));

        if !is_on_the_panel {
            return false;
        }

        if button != PointerButton::Left {
            return true;
        }

        let asked = self.with_the_panel(|panel, around| panel.pressed(x, y, around));

        if self.panel.as_ref().is_some_and(|panel| panel.is_sliding()) {
            self.pointer.holding = Some(Holding::Slider);
            self.pointer.steps_at = Some(Instant::now() + STEPS_AFTER);
        }

        self.do_what_is_asked(asked.unwrap_or_default());
        self.lay_out();
        self.point_at_the_panel();
        true
    }

    fn count(&mut self, button: PointerButton, at: u32) -> u32 {
        if button != PointerButton::Left {
            self.pointer.last = None;
            return 1;
        }

        let Pointer { x, y, .. } = self.pointer;
        let near = AGAIN_AS_NEAR_AS * self.measure.scale;

        let count = match self.pointer.last {
            Some(last)
                if at.wrapping_sub(last.at) < AGAIN_WITHIN
                    && (last.x - x).hypot(last.y - y) < near =>
            {
                last.count % 3 + 1
            }

            _ => 1,
        };

        self.pointer.last = Some(Press { at, x, y, count });
        count
    }

    fn press_the_chrome(&mut self, part: Part, button: PointerButton, count: u32) {
        match (part, button) {
            (Part::Tab(tab), PointerButton::Left) if count == 2 => {
                self.leave_the_settings();
                self.focus(tab);
                self.pointer.holding = None;
                self.open_naming(tab);
            }

            (Part::Tab(tab), PointerButton::Left) => {
                self.leave_the_settings();
                self.focus(tab);
                self.pointer.holding = Some(Holding::Tab(self.grip_on(tab)));
            }

            (Part::Tab(tab) | Part::CloseTab(tab), PointerButton::Middle)
            | (Part::CloseTab(tab), PointerButton::Left) => self.ask_to_close(tab),

            (Part::OpenTab, PointerButton::Left) => {
                self.leave_the_settings();
                self.open_tab();
            }

            (Part::Settings, PointerButton::Left) => self.open_settings(),

            (Part::SettingsTab, PointerButton::Left) if self.panel.is_none() => {
                self.open_settings();
            }

            (Part::LeaveSettings, PointerButton::Left)
            | (Part::LeaveSettings | Part::SettingsTab, PointerButton::Middle) => {
                self.close_the_settings();
            }

            (Part::Minimize, PointerButton::Left) => self.window.minimize(),
            (Part::Close, PointerButton::Left) => self.ask_to_close_the_window(),

            (Part::Maximize, PointerButton::Left) => {
                self.window.maximize(!self.extent.states.is_maximized);
            }

            (Part::Empty, PointerButton::Left) if count == 2 => {
                self.pointer.holding = None;

                if self.extent.can.maximize {
                    self.window.maximize(!self.extent.states.is_maximized);
                }
            }

            (Part::Empty, PointerButton::Left) => {
                self.pointer.holding = Some(Holding::Chrome {
                    x: self.pointer.x,
                    y: self.pointer.y,
                });
            }

            (Part::Tab(tab) | Part::CloseTab(tab), PointerButton::Right) => {
                self.open_the_menu_of_the_tab(tab);
            }

            (Part::OpenTab, PointerButton::Right) => self.open_the_menu_of_what_opens(),

            (_, PointerButton::Right) if self.extent.can.show_a_menu => {
                let margins = self.extent.margins();

                if let Some((x, y)) = self.pointer.surface {
                    self.window.show_menu(
                        x as i32 - margins.left as i32,
                        y as i32 - margins.top as i32,
                    );
                }
            }

            _ => {}
        }
    }

    fn press_the_screen(&mut self, button: PointerButton, count: u32) {
        let Some(shell) = self.shell() else {
            return;
        };

        if button == PointerButton::Left
            && let Some(thing) = self.pointer.link.clone()
        {
            self.open_a_thing(thing);
            return;
        }

        if self.is_told_to_programs(&shell) {
            let button = told(button);
            let at = self.cell_under_at(shell.pane);

            match &mut self.pointer.holding {
                Some(Holding::Told {
                    pane,
                    buttons,
                    last_at,
                }) if *pane == shell.pane => {
                    buttons.press(button);
                    *last_at = at;
                }

                _ => {
                    self.pointer.holding = Some(Holding::Told {
                        pane: shell.pane,
                        buttons: HeldButtons::of(button),
                        last_at: at,
                    });
                }
            }

            self.tell_at(shell.pane, MouseAction::Press(button), at);
            return;
        }

        match button {
            PointerButton::Left => {
                let by = match count {
                    _ if self.held.has(Modifiers::ALT) => By::Block,
                    1 => By::Letter,
                    2 => By::Word,
                    _ => By::Line,
                };
                let at = self.point_under();
                let mut terminal = shell.terminal();

                self.pointer.may_move_the_cursor &=
                    count == 1 && self.held.without_locks().is_empty() && !terminal.has_selection();

                if self.held.has(Modifiers::SHIFT) && count == 1 && terminal.has_selection() {
                    terminal.select_to(at);
                } else {
                    terminal.select(by, at);
                }

                drop(terminal);
                self.pointer.holding = Some(Holding::Selecting);
                self.stage.touched(shell.pane);
            }

            PointerButton::Middle => {
                if self.dress.config.terminal.middle_click_pastes {
                    self.paste_from(Clipboard::Primary);
                }
            }

            PointerButton::Right => match self.dress.config.terminal.right_click {
                RightClick::Menu => self.ask_for_a_menu(),
                RightClick::Paste => self.copy_or_paste(),

                RightClick::Extend => {
                    let at = self.point_under();

                    shell.terminal().select_to(at);
                    self.stage.touched(shell.pane);
                    self.copy(Clipboard::Primary);
                }
            },

            PointerButton::Back | PointerButton::Forward => {}
        }
    }

    fn release(&mut self, button: PointerButton) {
        if self.release_the_menu() {
            return;
        }

        match self.pointer.holding {
            Some(Holding::Told {
                pane, mut buttons, ..
            }) => {
                let button = told(button);

                if buttons.release(button) {
                    let at = self.cell_under_at(pane);

                    self.pointer.holding = (!buttons.is_empty()).then_some(Holding::Told {
                        pane,
                        buttons,
                        last_at: at,
                    });
                    self.tell_at(pane, MouseAction::Release(button), at);
                }
            }

            None => {}

            Some(holding) if button == PointerButton::Left => {
                self.pointer.holding = None;
                self.is_stale = true;
                self.pointer.scrolls_at = None;
                self.pointer.steps_at = None;

                if let Holding::Pane(Pull { pane, .. }) = holding {
                    self.land_the_pane(pane);
                }

                if holding == Holding::Slider {
                    let asked = self.with_the_panel(Panel::let_go);

                    self.do_what_is_asked(asked.unwrap_or_default());
                }

                if holding == Holding::Selecting {
                    self.move_the_shells_cursor();
                    self.copy(Clipboard::Primary);

                    if self.dress.config.terminal.copy_on_select {
                        self.copy(Clipboard::Clipboard);
                    }
                }
            }

            Some(_) => {}
        }
    }

    fn cell_under_in(&self, pane: PaneId) -> (Position, f32, f32) {
        let cells = self.place_of_pane(pane).cells;
        let width = self.layout.cell.width.get() as f32;
        let height = self.layout.cell.height.get() as f32;
        let x = (self.pointer.x - cells.x).clamp(0.0, (cells.width - 1.0).max(0.0));
        let y = (self.pointer.y - cells.y).clamp(0.0, (cells.height - 1.0).max(0.0));

        (
            Position {
                row: (y / height) as u16,
                column: (x / width) as u16,
            },
            x,
            y,
        )
    }

    fn cell_under_at(&self, pane: PaneId) -> (Position, u32, u32) {
        let (at, x, y) = self.cell_under_in(pane);

        (at, x as u32, y as u32)
    }

    fn cell_under(&self) -> (Position, f32, f32) {
        self.cell_under_in(self.aimed())
    }

    pub(super) fn point_under(&self) -> Point {
        let (at, ..) = self.cell_under();
        let width = self.layout.cell.width.get() as f32;

        let cells = self.place_aimed_at().cells;
        let x = self.pointer.x - cells.x - f32::from(at.column) * width;
        let down = (self.pointer.y - cells.y).clamp(0.0, cells.height - 1.0)
            / self.layout.cell.height.get() as f32;
        let (first, part) = self.shell_aimed_at().map_or((0, 0.0), |shell| {
            let terminal = shell.terminal();

            (terminal.first_line_seen(), terminal.part_of_a_line_above())
        });

        Point {
            line: first.saturating_add_signed((down - part).floor() as i64),
            column: at.column,
            is_past_the_middle: x > width / 2.0,
        }
    }

    fn select_to_the_pointer(&mut self) {
        if let Some(shell) = self.shell() {
            let at = self.point_under();

            shell.terminal().select_to(at);
            self.stage.touched(shell.pane);
        }
    }

    fn lines_past_the_edge(&self) -> i32 {
        let cells = self.place_aimed_at().cells;
        let height = self.layout.cell.height.get() as f32;
        let above = cells.y - self.pointer.y;
        let below = self.pointer.y - cells.bottom();

        if above > 0.0 {
            -((above / height) as i32 + 1)
        } else if below > 0.0 {
            (below / height) as i32 + 1
        } else {
            0
        }
    }

    fn scroll_later(&mut self) {
        if self.lines_past_the_edge() == 0 {
            self.pointer.scrolls_at = None;
        } else if self.pointer.scrolls_at.is_none() {
            self.pointer.scrolls_at = Some(Instant::now() + SCROLLS_EVERY);
        }
    }

    pub(super) fn step_while_held(&mut self, now: Instant) {
        if self.pointer.steps_at.is_none_or(|due| due > now) {
            return;
        }

        let has_stepped = self.with_the_panel(Panel::step_on) == Some(true);

        self.pointer.steps_at = has_stepped.then_some(now + STEPS_EVERY);
        self.is_stale |= has_stepped;
    }

    pub(super) fn scroll_while_selecting(&mut self, now: Instant) {
        if self.pointer.scrolls_at.is_none_or(|due| due > now) {
            return;
        }

        let past = self.lines_past_the_edge();
        let lines = past.unsigned_abs() as usize;

        self.scroll(if past < 0 {
            Scroll::Up(lines)
        } else {
            Scroll::Down(lines)
        });
        self.select_to_the_pointer();
        self.pointer.scrolls_at = Some(now + SCROLLS_EVERY);
    }

    pub(super) fn let_go_of_what_is_held(&mut self) {
        let Some(let_go) = self.pointer.let_go() else {
            return;
        };

        self.is_stale = true;

        match let_go {
            LetGo::Nothing => {}

            LetGo::Buttons {
                pane,
                buttons,
                last_at,
            } => {
                for button in buttons.iter() {
                    self.tell_at(pane, MouseAction::Release(button), last_at);
                }
            }

            LetGo::Pane => {
                self.landing = None;
            }

            LetGo::Slider => {
                let asked = self.with_the_panel(Panel::let_go);

                self.do_what_is_asked(asked.unwrap_or_default());
            }
        }
    }

    pub(super) fn release_held_buttons_in(&mut self, panes: &[PaneId]) {
        if let Some(Holding::Told { pane, .. }) = self.pointer.holding
            && panes.contains(&pane)
        {
            self.let_go_of_what_is_held();
        }
    }

    fn tell(&self, action: MouseAction) {
        let pane = self.aimed();
        let at = self.cell_under_at(pane);

        self.tell_at(pane, action, at);
    }

    fn tell_at(&self, pane: PaneId, action: MouseAction, (at, x, y): (Position, u32, u32)) {
        let Some(open) = self.open.get(&pane) else {
            return;
        };

        let event = MouseEvent {
            action,
            at,
            x,
            y,
            modifiers: self.held,
        };
        let bytes = reported(&event, open.shell.terminal().modes());

        if let Some(bytes) = bytes {
            self.stage.struck();
            open.shell.write(&bytes);
        }
    }

    fn tell_of_a_move(&mut self) {
        let pane = match self.pointer.holding {
            Some(Holding::Told { pane, .. }) => pane,
            _ => self.aimed(),
        };
        let Some(open) = self.open.get(&pane) else {
            return;
        };
        let shell = Arc::clone(&open.shell);

        if !self.is_told_to_programs(&shell)
            || !self
                .place_of_pane(pane)
                .body
                .holds(self.pointer.x, self.pointer.y)
                && self.pointer.holding.is_none()
        {
            return;
        }

        let is_by_pixels = shell.terminal().modes().mouse_encoding == MouseEncoding::SgrPixels;
        let place @ (at, x, y) = self.cell_under_at(pane);

        let here = if is_by_pixels { (at, x, y) } else { (at, 0, 0) };

        if self.pointer.told_at == Some(here) {
            return;
        }

        self.pointer.told_at = Some(here);

        let button = match &mut self.pointer.holding {
            Some(Holding::Told {
                buttons, last_at, ..
            }) => {
                *last_at = place;
                buttons.first()
            }

            _ => None,
        };

        self.tell_at(pane, MouseAction::Move(button), place);
    }

    fn wheel(&mut self, across: f64, down: f64, is_smooth: bool) {
        if self.question.is_some() {
            return;
        }

        let (x, y) = (self.pointer.x, self.pointer.y);
        let by = down as f32 * self.measure.plain.height;

        if let Some(palette) = &mut self.palette {
            let by = if is_smooth {
                (down * PIXELS_A_LINE * f64::from(self.extent.factor())) as f32
            } else {
                by
            };

            palette.scroll(by, (x, y), is_smooth, &self.layout.room, &self.measure);
            self.is_stale = true;
            return;
        }

        if self.scroll_the_menu(by) {
            return;
        }

        let is_scrolled = self.with_the_panel(|panel, around| {
            let is_on_the_panel = panel.holds(x, y, around);

            if is_on_the_panel {
                panel.scroll(by, (x, y), is_smooth, around);
            }

            is_on_the_panel
        });

        if is_scrolled == Some(true) {
            self.is_stale = true;
            self.point_at_the_panel();
            return;
        }

        if self
            .layout
            .chrome
            .as_ref()
            .is_some_and(|chrome| chrome.whole.holds(x, y))
        {
            if !is_smooth && down != 0.0 {
                self.focus_beside(down > 0.0);
            }

            return;
        }

        self.wheel_over_the_screen(across, down, is_smooth);
    }

    fn let_go_of_the_scroll(&mut self) {
        let now = Instant::now();
        let speed = self.pointer.flick.let_go(now);
        let coasts = !self.dress.motions().is_still;

        if let Some((speed, shell)) = speed.filter(|_| coasts).zip(self.shell_aimed_at()) {
            shell.terminal().coast(speed, now);
            self.stage.touched(shell.pane);
        }
    }

    fn halt_what_coasts(&self) {
        let shown = self.layout.places.iter();

        for open in shown.filter_map(|place| self.open.get(&place.pane)) {
            open.shell.terminal().halt(Instant::now());
        }
    }

    fn zoom_by_the_wheel(&mut self, down: f64, is_smooth: bool) {
        const LINES_A_STEP: f64 = 6.0;

        let notches = if is_smooth {
            down / LINES_A_STEP
        } else {
            down / LINES_A_NOTCH
        };
        let steps = whole(&mut self.pointer.unscrolled.1, notches, 1.0);

        if steps != 0 {
            self.zoom(self.dress.zoom * ZOOM_STEP.powi(-steps));
        }
    }

    fn wheel_over_the_screen(&mut self, across: f64, down: f64, is_smooth: bool) {
        let Some(shell) = self.shell_aimed_at() else {
            return;
        };

        let zooms = self.dress.config.terminal.ctrl_wheel_zooms
            && self.held.without_locks() == Modifiers::CONTROL;

        if zooms {
            self.zoom_by_the_wheel(down, is_smooth);
            return;
        }

        let is_told = self.is_told_to_programs(&shell);
        let config = &self.dress.config.terminal;

        if is_smooth && config.smooth_scrolling && !is_told && !shell.terminal().is_alternate() {
            let pixels = down * PIXELS_A_LINE * f64::from(self.extent.factor());
            let lines = pixels / f64::from(self.layout.cell.height.get());

            shell.terminal().scroll_finely(-lines as f32);
            self.pointer.flick.moved(-lines as f32, Instant::now());
            self.stage.touched(shell.pane);
            return;
        }

        let down = if is_told || is_smooth {
            down
        } else {
            down / LINES_A_NOTCH * f64::from(config.wheel_lines.a_notch())
        };
        let a_step = if is_told { 3.0 } else { 1.0 };

        let steps_down = whole(&mut self.pointer.unscrolled.1, down, a_step);
        let steps_across = whole(&mut self.pointer.unscrolled.0, across, a_step);

        if is_told {
            let down = if steps_down < 0 {
                Button::WheelUp
            } else {
                Button::WheelDown
            };
            let across = if steps_across < 0 {
                Button::WheelLeft
            } else {
                Button::WheelRight
            };

            for (steps, button) in [(steps_down, down), (steps_across, across)] {
                for _ in 0..steps.unsigned_abs() {
                    self.tell(MouseAction::Press(button));
                }
            }

            return;
        }

        let lines = steps_down.unsigned_abs() as usize;

        if lines == 0 {
            return;
        }

        let terminal = shell.terminal();
        let is_typed = terminal.is_alternate() && terminal.modes().alternate_scroll;

        if is_typed {
            let key = if steps_down < 0 { Key::Up } else { Key::Down };
            let event = KeyEvent::pressed(key, Modifiers::NONE);
            let bytes = typed(
                &event,
                terminal.modes(),
                terminal.keyboard_flags(),
                terminal.other_keys(),
            );

            drop(terminal);
            self.stage.struck();
            shell.write(&bytes.unwrap_or_default().repeat(lines));
            return;
        }

        drop(terminal);
        shell.terminal().scroll(if steps_down < 0 {
            Scroll::Up(lines)
        } else {
            Scroll::Down(lines)
        });
        self.stage.touched(shell.pane);
    }

    fn move_the_shells_cursor(&mut self) {
        let may_move = std::mem::take(&mut self.pointer.may_move_the_cursor)
            && self.dress.config.terminal.click_moves_cursor;
        let Some(shell) = self.shell().filter(|_| may_move) else {
            return;
        };

        if shell.terminal().has_selection() {
            return;
        }

        let at = self.point_under();

        self.reach_in(
            &shell,
            Edge {
                line: at.line,
                column: at.column,
            },
        );
    }

    pub(super) fn take_a_thing_under(&mut self, pane: PaneId, thing: Option<Thing>) {
        let at = self.point_under();
        let is_still_there = self.pointer.sought.is_some()
            && self.aimed() == pane
            && thing.as_ref().is_some_and(|thing| {
                thing
                    .link
                    .on
                    .iter()
                    .any(|(line, columns)| *line == at.line && columns.contains(&at.column))
            });

        if is_still_there {
            self.pointer.link = thing;
            self.is_stale = true;
            self.point();
        }
    }

    pub(super) fn found_under(&self, shell: &Shell) -> Option<Found> {
        let at = self.point_under();
        let terminal = shell.terminal();

        match terminal.link_at(at.line, at.column) {
            Some(link) => Some(Found::Address(link)),

            None => Some(terminal.paths_at(at.line, at.column))
                .filter(|paths| !paths.is_empty())
                .map(Found::Path),
        }
    }

    pub(super) fn is_over_the_cells(&self) -> bool {
        self.place_aimed_at()
            .cells
            .holds(self.pointer.x, self.pointer.y)
    }

    pub(super) fn look_for_a_link(&mut self) {
        let is_wanted = self.held.has(Modifiers::CONTROL)
            && self.pointer.surface.is_some()
            && self.is_over_the_cells();
        let shell = self.shell_aimed_at().filter(|_| is_wanted);

        let found = shell.as_ref().and_then(|shell| self.found_under(shell));

        if found == self.pointer.sought {
            return;
        }

        self.pointer.sought.clone_from(&found);

        if self.pointer.link.take().is_some() {
            self.is_stale = true;
            self.point();
        }

        if let (Some(shell), Some(found)) = (shell, found) {
            self.seeker.ask(Wanted::Under {
                shell,
                host: self.host.clone(),
                found,
            });
        }
    }
}

fn whole(left: &mut f64, moved: f64, a_step: f64) -> i32 {
    if left.signum() != moved.signum() && moved != 0.0 {
        *left = 0.0;
    }

    *left += moved;

    let steps = (*left / a_step).trunc();

    *left -= steps * a_step;
    steps as i32
}

fn told(button: PointerButton) -> Button {
    match button {
        PointerButton::Left => Button::Left,
        PointerButton::Middle => Button::Middle,
        PointerButton::Right => Button::Right,
        PointerButton::Back => Button::Back,
        PointerButton::Forward => Button::Forward,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use vibeterm_core::Position;
    use vibeterm_ui::{PaneId, TabId};
    use vibeterm_vt::Button;

    use super::{Grip, HeldButtons, Holding, LetGo, Pointer, Pull, whole};

    #[test]
    fn letting_go_of_each_holding_leaves_the_right_state_and_does_nothing_again() {
        let now = Instant::now();
        let pane = PaneId::another();
        let tab = TabId::another();
        let last_at = (Position { row: 2, column: 3 }, 16, 32);
        let buttons = HeldButtons::of(Button::Left);

        let cases = [
            (Holding::Selecting, LetGo::Nothing, false, true),
            (
                Holding::Told {
                    pane,
                    buttons,
                    last_at,
                },
                LetGo::Buttons {
                    pane,
                    buttons,
                    last_at,
                },
                true,
                true,
            ),
            (
                Holding::Tab(Grip {
                    tab,
                    pressed: (10.0, 10.0),
                    within: (4.0, 4.0),
                    is_pulled: true,
                }),
                LetGo::Nothing,
                true,
                true,
            ),
            (
                Holding::Pane(Pull {
                    pane,
                    pressed: (20.0, 20.0),
                    is_pulled: true,
                }),
                LetGo::Pane,
                true,
                true,
            ),
            (Holding::Divider(0), LetGo::Nothing, true, true),
            (Holding::Slider, LetGo::Slider, true, false),
            (Holding::Scrollbar, LetGo::Nothing, true, true),
            (
                Holding::Chrome { x: 5.0, y: 6.0 },
                LetGo::Nothing,
                true,
                true,
            ),
        ];

        for (holding, expected, keeps_scroll, keeps_step) in cases {
            let mut pointer = Pointer {
                holding: Some(holding),
                told_at: Some(last_at),
                scrolls_at: Some(now),
                steps_at: Some(now),
                may_move_the_cursor: true,
                ..Pointer::default()
            };

            assert_eq!(pointer.let_go(), Some(expected));
            assert_eq!(pointer.holding, None);
            assert_eq!(pointer.pulled(), None);
            assert_eq!(pointer.pulled_pane(), None);
            assert!(!pointer.is_pulling_a_divider());
            assert_eq!(pointer.scrolls_at.is_some(), keeps_scroll);
            assert_eq!(pointer.steps_at.is_some(), keeps_step);
            assert_eq!(pointer.may_move_the_cursor, keeps_scroll);
            assert_eq!(
                pointer.told_at.is_some(),
                !matches!(holding, Holding::Told { .. })
            );
            assert_eq!(pointer.let_go(), None);
        }
    }

    #[test]
    fn small_moves_add_up_to_whole_lines_and_a_turn_starts_afresh() {
        let mut left = 0.0;

        assert_eq!(whole(&mut left, 0.6, 1.0), 0);
        assert_eq!(whole(&mut left, 0.6, 1.0), 1);
        assert_eq!(whole(&mut left, -0.9, 1.0), 0);
        assert_eq!(whole(&mut left, -0.2, 1.0), -1);
        assert_eq!(whole(&mut left, -3.0, 1.0), -3);
    }

    #[test]
    fn two_buttons_held_release_in_either_order_and_keep_the_first_for_drags() {
        let mut held = HeldButtons::of(Button::Left);

        assert!(held.press(Button::Right));
        assert!(!held.press(Button::Right));
        assert_eq!(held.first(), Some(Button::Left));
        assert_eq!(
            held.iter().collect::<Vec<Button>>(),
            vec![Button::Left, Button::Right]
        );

        assert!(held.release(Button::Left));
        assert!(!held.release(Button::Left));
        assert_eq!(held.first(), Some(Button::Right));
        assert!(!held.is_empty());

        assert!(held.release(Button::Right));
        assert_eq!(held.first(), None);
        assert!(held.is_empty());

        let mut held = HeldButtons::of(Button::Left);

        assert!(held.press(Button::Right));
        assert!(held.release(Button::Right));
        assert_eq!(held.first(), Some(Button::Left));
        assert!(!held.is_empty());

        assert!(held.release(Button::Left));
        assert!(held.is_empty());
    }
}
