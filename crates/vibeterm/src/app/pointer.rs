use std::{
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use vibeterm_core::{Key, KeyEvent, Modifiers, Position};
use vibeterm_ui::{Part, Searched, TabId};
use vibeterm_vt::{
    Button, By, LinkSeen, MouseAction, MouseEncoding, MouseEvent, MouseTracking, Point, Scroll,
    reported, typed,
};
use vibeterm_wayland::{Clipboard, Pointed, PointerButton, PointerShape};

use super::{App, Content};

const AGAIN_WITHIN: u32 = 400;
const AGAIN_AS_NEAR_AS: f32 = 5.0;
const MOVES_AFTER: f32 = 4.0;
const SCROLLS_EVERY: Duration = Duration::from_millis(30);
const OPENED: [&str; 7] = [
    "https://", "http://", "file://", "mailto:", "ftp://", "ssh://", "git://",
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Holding {
    Selecting,
    Told(Button),
    Tab(TabId),
    Bar { x: f32, y: f32 },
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
    x: f32,
    y: f32,
    holding: Option<Holding>,
    last: Option<Press>,
    told_at: Option<(Position, u32, u32)>,
    unscrolled: (f64, f64),
    pub over_the_bar: Option<Part>,
    pub link: Option<LinkSeen>,
    pub is_hidden: bool,
    pub scrolls_at: Option<Instant>,
}

impl Pointer {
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
                self.pointer.over_the_bar = None;
                self.is_stale = true;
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

            Some(Holding::Tab(tab)) => {
                if let Some(bar) = &self.layout.bar
                    && let Some(from) = self.tabs.place_of(tab)
                {
                    let before = bar.place_at(inner_x);
                    let to = if before > from { before - 1 } else { before };

                    if to != from {
                        self.tabs.move_to(tab, to);
                        self.is_stale = true;
                    }
                }
            }

            Some(Holding::Bar { x, y }) => {
                if (inner_x - x).hypot(inner_y - y) > MOVES_AFTER * self.measure.scale {
                    self.pointer.holding = None;
                    self.window.start_moving();
                }
            }

            None => {
                self.tell_of_a_move();
                self.look_for_a_link();
            }
        }

        let over = if self.question.is_some() {
            None
        } else {
            self.part_under()
        };

        if over != self.pointer.over_the_bar {
            self.pointer.over_the_bar = over;
            self.is_stale = true;
        }

        self.point();
    }

    fn part_under(&self) -> Option<Part> {
        let (x, y) = self.pointer.surface?;

        if self.extent.edges_at(x, y).is_some() {
            return None;
        }

        self.layout
            .bar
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
        let body = self.layout.body;

        if let Some(sides) = self.extent.edges_at(x, y) {
            return PointerShape::Resize(sides);
        }

        if self.question.is_some() || !body.holds(px, py) {
            return PointerShape::Arrow;
        }

        if self
            .search
            .as_ref()
            .is_some_and(|search| search.part_at(px, py, body, &self.measure).is_some())
        {
            return PointerShape::Arrow;
        }

        match self.contents.get(&self.tabs.focused().id) {
            Some(Content::Shell { .. }) if self.pointer.is_hidden => PointerShape::Hidden,
            Some(Content::Shell { .. }) if self.pointer.link.is_some() => PointerShape::Hand,

            Some(Content::Shell { shell, pointer }) => pointer.unwrap_or_else(|| {
                if self.is_told_to_programs(shell) {
                    PointerShape::Arrow
                } else {
                    PointerShape::Text
                }
            }),

            Some(Content::Settings(panel))
                if panel.is_over_a_control(px, py, body, &self.told(), &self.measure) =>
            {
                PointerShape::Hand
            }

            _ => PointerShape::Arrow,
        }
    }

    fn is_told_to_programs(&self, shell: &crate::shell::Shell) -> bool {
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
            let answer = question.answer_at(px, py, self.layout.body, &self.measure);

            self.take_answer(answer);
            return;
        }

        let part = self.layout.bar.as_ref().and_then(|bar| bar.part_at(px, py));

        if let Some(part) = part {
            self.press_the_bar(part, button, count);
            return;
        }

        let searched = self
            .search
            .as_ref()
            .and_then(|search| search.part_at(px, py, self.layout.body, &self.measure));

        if let Some(searched) = searched {
            if searched != Searched::Nothing {
                self.search_on(searched);
            }

            return;
        }

        let tab = self.tabs.focused().id;

        match self.contents.remove(&tab) {
            Some(Content::Settings(mut panel)) => {
                let asked = if button == PointerButton::Left {
                    panel.pressed(px, py, self.layout.body, &self.told(), &self.measure)
                } else {
                    Vec::new()
                };

                self.contents.insert(tab, Content::Settings(panel));
                self.do_what_is_asked(asked);
            }

            Some(content) => {
                self.contents.insert(tab, content);
                self.press_the_screen(button, count);
            }

            None => {}
        }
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

    fn press_the_bar(&mut self, part: Part, button: PointerButton, count: u32) {
        match (part, button) {
            (Part::Tab(tab), PointerButton::Left) => {
                self.focus(tab);
                self.pointer.holding = Some(Holding::Tab(tab));
            }

            (Part::Tab(tab) | Part::CloseTab(tab), PointerButton::Middle)
            | (Part::CloseTab(tab), PointerButton::Left) => self.ask_to_close(tab),

            (Part::OpenTab, PointerButton::Left) => self.open_tab(),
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
                self.pointer.holding = Some(Holding::Bar {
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
                self.stage.touched(shell.tab);
            }

            PointerButton::Middle => self.paste_from(Clipboard::Primary),

            PointerButton::Right => {
                let at = self.point_under();

                shell.terminal().select_to(at);
                self.stage.touched(shell.tab);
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
                self.pointer.scrolls_at = None;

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
        let cells = self.layout.cells;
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
        let x = self.pointer.x - self.layout.cells.x - f32::from(at.column) * width;
        let first = self
            .shell()
            .map_or(0, |shell| shell.terminal().first_line_seen());

        Point {
            line: first + u64::from(at.row),
            column: at.column,
            is_past_the_middle: x > width / 2.0,
        }
    }

    fn select_to_the_pointer(&mut self) {
        if let Some(shell) = self.shell() {
            let at = self.point_under();

            shell.terminal().select_to(at);
            self.stage.touched(shell.tab);
        }
    }

    fn lines_past_the_edge(&self) -> i32 {
        let cells = self.layout.cells;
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
        let Some(shell) = self.shell() else {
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
        let Some(shell) = self.shell() else {
            return;
        };

        if !self.is_told_to_programs(&shell)
            || !self.layout.body.holds(self.pointer.x, self.pointer.y)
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

        let tab = self.tabs.focused().id;

        if self
            .layout
            .bar
            .as_ref()
            .is_some_and(|bar| bar.whole.holds(self.pointer.x, self.pointer.y))
        {
            if !is_smooth && down != 0.0 {
                self.focus_beside(down > 0.0);
            }

            return;
        }

        if let Some(Content::Settings(mut panel)) = self.contents.remove(&tab) {
            let by = down as f32 * self.measure.letter_height;

            panel.scroll(by, self.layout.body, &self.told(), &self.measure);
            self.contents.insert(tab, Content::Settings(panel));
            self.is_stale = true;
            return;
        }

        self.wheel_over_the_screen(across, down);
    }

    fn wheel_over_the_screen(&mut self, across: f64, down: f64) {
        let Some(shell) = self.shell() else {
            return;
        };

        let is_told = self.is_told_to_programs(&shell);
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
        self.scroll(if steps_down < 0 {
            Scroll::Up(lines)
        } else {
            Scroll::Down(lines)
        });
    }

    pub(super) fn look_for_a_link(&mut self) {
        let is_wanted = self.held.has(Modifiers::CONTROL)
            && self.pointer.surface.is_some()
            && self.layout.cells.holds(self.pointer.x, self.pointer.y);
        let link = is_wanted
            .then(|| {
                let shell = self.shell()?;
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
