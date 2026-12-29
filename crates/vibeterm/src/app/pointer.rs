use std::{
    process::{Command, Stdio},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use vibeterm_config::Design;
use vibeterm_core::{Key, KeyEvent, Modifiers, Position};
use vibeterm_ui::{Divider, PaneId, PanePart, Part, Searched};
use vibeterm_vt::{
    Button, By, LinkSeen, MouseAction, MouseEncoding, MouseEvent, MouseTracking, Point, Scroll,
    reported, typed,
};
use vibeterm_wayland::{
    Clipboard, LINES_A_NOTCH, PIXELS_A_LINE, Pointed, PointerButton, PointerShape,
};

use super::{App, carrying::Grip};
use crate::{layout::Place, shell::Shell};

const AGAIN_WITHIN: u32 = 400;
const AGAIN_AS_NEAR_AS: f32 = 5.0;
const MOVES_AFTER: f32 = 4.0;
const REACHES: f32 = 4.0;
const SCROLLS_EVERY: Duration = Duration::from_millis(30);
const OPENED: [&str; 7] = [
    "https://", "http://", "file://", "mailto:", "ftp://", "ssh://", "git://",
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pull {
    pub pane: PaneId,
    pub pressed: (f32, f32),
    pub is_pulled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Holding {
    Selecting,
    Told(Button),
    Tab(Grip),
    Pane(Pull),
    Divider(usize),
    Slider,
    Scrollbar,
    Chrome { x: f32, y: f32 },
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
    pub over_the_chrome: Option<Part>,
    pub over_a_pane: Option<PanePart>,
    over_a_divider: Option<Divider>,
    pub is_at_the_chrome: bool,
    pub is_at_the_scrollbar: bool,
    pub link: Option<LinkSeen>,
    pub is_hidden: bool,
    pub scrolls_at: Option<Instant>,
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
        self.told_at = None;
        self.scrolls_at = None;
        self.unscrolled = (0.0, 0.0);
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

            Pointed::Left => {
                self.pointer.surface = None;
                self.pointer.link = None;
                self.pointer.over_the_chrome = None;
                self.pointer.over_a_pane = None;
                self.pointer.over_a_divider = None;
                self.pointer.is_at_the_chrome = false;
                self.pointer.is_at_the_scrollbar = false;
                self.is_stale = true;
                self.point_at_the_panel();
            }
        }
    }

    fn move_pointer(&mut self, x: f64, y: f64) {
        let (inner_x, inner_y) = self.extent.within(x, y);

        self.pointer.surface = Some((x, y));
        self.pointer.is_hidden = false;
        self.pointer.x = inner_x;
        self.pointer.y = inner_y;

        match self.pointer.holding {
            Some(Holding::Selecting) => {
                self.select_to_the_pointer();
                self.scroll_later();
            }

            Some(Holding::Told(_)) => self.tell_of_a_move(),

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

            None if self.palette.is_some() => {}

            None => {
                self.tell_of_a_move();
                self.look_for_a_link();
            }
        }

        self.look_at_the_chrome();
        self.point_at_the_panel();
        self.point_at_the_palette();
        self.point();
    }

    fn look_at_the_chrome(&mut self) {
        let over = if self.question.is_some() || self.palette.is_some() {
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

        let has_opened =
            is_at_the_chrome != self.pointer.is_at_the_chrome && self.design() == Design::Hairline;

        self.is_stale |= over != self.pointer.over_the_chrome
            || over_a_pane != self.pointer.over_a_pane
            || over_a_divider != self.pointer.over_a_divider
            || is_at_the_scrollbar != self.pointer.is_at_the_scrollbar
            || has_opened;
        self.pointer.over_the_chrome = over;
        self.pointer.over_a_pane = over_a_pane;
        self.pointer.over_a_divider = over_a_divider;
        self.pointer.is_at_the_chrome = is_at_the_chrome;
        self.pointer.is_at_the_scrollbar = is_at_the_scrollbar;

        if has_opened {
            self.lay_out();
        }
    }

    fn is_over_the_panes(&self) -> bool {
        self.is_within()
            && self.question.is_none()
            && self.palette.is_none()
            && self.pointer.holding.is_none()
            && !self.is_covered()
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
            .map(|divider| divider.share_at(x, y));

        if let Some(share) = share {
            self.tabs.focused_mut().split_mut().set_share(place, share);
            self.is_stale = true;
        }
    }

    pub(super) fn aimed(&self) -> PaneId {
        match self.pointer.holding {
            Some(Holding::Selecting | Holding::Told(_) | Holding::Scrollbar) => self.focused_pane(),
            _ => self
                .layout
                .pane_at(self.pointer.x, self.pointer.y)
                .unwrap_or_else(|| self.focused_pane()),
        }
    }

    fn place_aimed_at(&self) -> Place {
        self.layout
            .place_of(self.aimed())
            .copied()
            .unwrap_or(self.layout.places[0])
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
            self.wear_what_is_tried();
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
            return PointerShape::Arrow;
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

            if self.design() != Design::Beside || panel.holds(px, py, &self.around()) {
                return PointerShape::Arrow;
            }
        }

        let is_over_the_search = self.search.as_ref().is_some_and(|search| {
            search
                .part_at(px, py, &self.room_beside_the_panel(), &self.measure)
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

        if self.question.is_some()
            || self.palette.is_some()
            || self.pointer.over_a_pane.is_some()
            || is_over_the_search
            || self.pointer.is_at_the_chrome
            || self.pointer.over_the_chrome.is_some()
            || self.pointer.is_at_the_scrollbar
            || !self.layout.body.holds(px, py)
        {
            return PointerShape::Arrow;
        }

        let Some(open) = self.open.get(&self.aimed()) else {
            return PointerShape::Arrow;
        };

        if self.pointer.is_hidden {
            return PointerShape::Hidden;
        }

        if self.pointer.link.is_some() {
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
        let Some((x, y)) = self.pointer.surface else {
            return;
        };
        let (px, py) = (self.pointer.x, self.pointer.y);
        let count = self.count(button, at);

        self.pointer.is_hidden = false;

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

        if self.panel.is_some() {
            self.give_the_terminal_the_keys();

            if self.panel.is_none() {
                return;
            }
        }

        let searched = self.search.as_ref().and_then(|search| {
            search.part_at(px, py, &self.room_beside_the_panel(), &self.measure)
        });

        if let Some(searched) = searched {
            if searched != Searched::Nothing {
                self.search_on(searched);
            }

            return;
        }

        if self.press_what_parts_the_panes(button, count) {
            return;
        }

        if self.layout.pane_at(px, py).is_some() {
            self.focus_pane(self.aimed());
            self.look_for_a_link();
        }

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
            | (PanePart::Bar(pane) | PanePart::Close(pane), PointerButton::Middle) => {
                self.ask_to_close_the_pane(pane);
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

        let asked = self.with_the_panel(|panel, around| {
            panel.take_the_keys();
            panel.pressed(x, y, around)
        });

        if self.panel.as_ref().is_some_and(|panel| panel.is_sliding()) {
            self.pointer.holding = Some(Holding::Slider);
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
            (Part::Tab(tab), PointerButton::Left) => {
                self.give_the_terminal_the_keys();
                self.focus(tab);
                self.pointer.holding = Some(Holding::Tab(self.grip_on(tab)));
            }

            (Part::Tab(tab) | Part::CloseTab(tab), PointerButton::Middle)
            | (Part::CloseTab(tab), PointerButton::Left) => self.ask_to_close(tab),

            (Part::OpenTab, PointerButton::Left) => {
                self.give_the_terminal_the_keys();
                self.open_tab();
            }

            (Part::Settings, PointerButton::Left) if self.panel.is_some() => {
                self.close_the_settings();
            }

            (Part::Settings, PointerButton::Left) => self.open_settings(),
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
            && let Some(link) = &self.pointer.link
        {
            open(&link.address);
            return;
        }

        if self.is_told_to_programs(&shell) {
            let button = told(button);

            self.pointer.holding = Some(Holding::Told(button));
            self.tell(MouseAction::Press(button));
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

                if self.held.has(Modifiers::SHIFT) && count == 1 && terminal.has_selection() {
                    terminal.select_to(at);
                } else {
                    terminal.select(by, at);
                }

                drop(terminal);
                self.pointer.holding = Some(Holding::Selecting);
                self.stage.touched(shell.pane);
            }

            PointerButton::Middle => self.paste_from(Clipboard::Primary),

            PointerButton::Right => {
                let at = self.point_under();

                shell.terminal().select_to(at);
                self.stage.touched(shell.pane);
                self.copy(Clipboard::Primary);
            }

            PointerButton::Back | PointerButton::Forward => {}
        }
    }

    fn release(&mut self, button: PointerButton) {
        match self.pointer.holding {
            Some(Holding::Told(held)) if held == told(button) => {
                self.pointer.holding = None;
                self.tell(MouseAction::Release(held));
            }

            Some(Holding::Told(_)) | None => {}

            Some(holding) if button == PointerButton::Left => {
                self.pointer.holding = None;
                self.is_stale = true;
                self.pointer.scrolls_at = None;

                if let Holding::Pane(Pull { pane, .. }) = holding {
                    self.land_the_pane(pane);
                }

                if holding == Holding::Slider
                    && let Some(panel) = &mut self.panel
                {
                    panel.let_go();
                }

                if holding == Holding::Selecting {
                    self.copy(Clipboard::Primary);

                    if self.dress.config.terminal.copy_on_select {
                        self.copy(Clipboard::Clipboard);
                    }
                }
            }

            Some(_) => {}
        }
    }

    fn cell_under(&self) -> (Position, f32, f32) {
        let cells = self.place_aimed_at().cells;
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

    fn point_under(&self) -> Point {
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

    fn tell(&self, action: MouseAction) {
        let Some(shell) = self.shell_aimed_at() else {
            return;
        };
        let (at, x, y) = self.cell_under();

        let event = MouseEvent {
            action,
            at,
            x: x as u32,
            y: y as u32,
            modifiers: self.held,
        };
        let bytes = reported(&event, shell.terminal().modes());

        if let Some(bytes) = bytes {
            self.stage.struck();
            shell.write(&bytes);
        }
    }

    fn tell_of_a_move(&mut self) {
        let Some(shell) = self.shell_aimed_at() else {
            return;
        };

        if !self.is_told_to_programs(&shell)
            || !self
                .place_aimed_at()
                .body
                .holds(self.pointer.x, self.pointer.y)
                && self.pointer.holding.is_none()
        {
            return;
        }

        let is_by_pixels = shell.terminal().modes().mouse_encoding == MouseEncoding::SgrPixels;
        let (at, x, y) = self.cell_under();

        let here = if is_by_pixels {
            (at, x as u32, y as u32)
        } else {
            (at, 0, 0)
        };

        if self.pointer.told_at == Some(here) {
            return;
        }

        self.pointer.told_at = Some(here);
        self.tell(MouseAction::Move(match self.pointer.holding {
            Some(Holding::Told(button)) => Some(button),
            _ => None,
        }));
    }

    fn wheel(&mut self, across: f64, down: f64, is_smooth: bool) {
        if self.question.is_some() {
            return;
        }

        if let Some(palette) = &mut self.palette {
            palette.scroll(down.signum() as i32);
            self.is_stale = true;
            return;
        }

        let (x, y) = (self.pointer.x, self.pointer.y);
        let by = down as f32 * self.measure.plain.height;

        let is_scrolled = self.with_the_panel(|panel, around| {
            let is_on_the_panel = panel.holds(x, y, around);

            if is_on_the_panel {
                panel.scroll(by, is_smooth, around);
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

        if self.panel.is_some() && self.design() != Design::Beside {
            return;
        }

        self.wheel_over_the_screen(across, down, is_smooth);
    }

    fn wheel_over_the_screen(&mut self, across: f64, down: f64, is_smooth: bool) {
        let Some(shell) = self.shell_aimed_at() else {
            return;
        };

        let is_told = self.is_told_to_programs(&shell);
        let config = &self.dress.config.terminal;

        if is_smooth && config.smooth_scrolling && !is_told && !shell.terminal().is_alternate() {
            let pixels = down * PIXELS_A_LINE * f64::from(self.extent.factor());
            let lines = pixels / f64::from(self.layout.cell.height.get());

            shell.terminal().scroll_finely(-lines as f32);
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

    pub(super) fn look_for_a_link(&mut self) {
        let is_wanted = self.held.has(Modifiers::CONTROL)
            && self.pointer.surface.is_some()
            && self
                .place_aimed_at()
                .cells
                .holds(self.pointer.x, self.pointer.y);
        let link = is_wanted
            .then(|| {
                let shell = self.shell_aimed_at()?;
                let at = self.point_under();

                let link = shell.terminal().link_at(at.line, at.column);

                link.filter(|link| can_be_opened(&link.address))
            })
            .flatten();

        if link != self.pointer.link {
            self.pointer.link = link;
            self.is_stale = true;
            self.point();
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

fn can_be_opened(address: &str) -> bool {
    let lower = address.to_ascii_lowercase();

    OPENED.iter().any(|scheme| lower.starts_with(scheme))
}

fn open(address: &str) {
    let opened = Command::new("xdg-open")
        .arg(address)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    match opened {
        Ok(mut child) => {
            thread::spawn(move || child.wait());
        }

        Err(error) => {
            tracing::warn!(
                error = &error as &dyn std::error::Error,
                "nothing opens links"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{can_be_opened, whole};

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
    fn only_an_address_of_a_known_kind_is_opened() {
        assert!(can_be_opened("HTTPS://example.org"));
        assert!(!can_be_opened("--version"));
        assert!(!can_be_opened("javascript:alert(1)"));
    }
}
