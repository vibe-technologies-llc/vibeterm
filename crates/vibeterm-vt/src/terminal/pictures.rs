use std::{ops::RangeInclusive, sync::Arc};

use vibeterm_core::PixelSize;
use vibeterm_image::{
    Done, Error, Picture, Place,
    kitty::{Action, Command, Medium, Quiet},
};

use super::Terminal;
use crate::reflow::Mark;

const MOST_PLACEMENTS: usize = 4096;
const MOST_CELLS: u32 = 10_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Debug)]
pub struct Shown {
    pub serial: u64,
    pub picture: Arc<Picture>,
    pub source: Spot,
    pub on: Spot,
    pub depth: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub picture: u32,
    pub id: u32,
    pub anchor: Mark,
    pub on_alternate: bool,
    pub by_placeholder: bool,
    pub source: Spot,
    pub offset: PixelSize,
    pub size: PixelSize,
    pub columns: u32,
    pub rows: u32,
    pub depth: i32,
    above_zero: u32,
    pub(super) scrolled_past: Option<u64>,
}

impl Terminal {
    pub(super) fn do_picture_command(&mut self, command: &[u8]) {
        let Some(command) = Command::read(command) else {
            return;
        };

        let is_sent = matches!(
            command.action,
            Action::Transmit | Action::TransmitAndPlace | Action::Query
        );

        let goes_on_sending = self.pictures.is_receiving()
            && !matches!(command.action, Action::Place | Action::Delete);

        if is_sent || goes_on_sending {
            self.job = self.pictures.arrived(command);
            return;
        }

        self.pictures.give_up_what_arrives();

        match command.action {
            Action::Place => {
                let id = match command.number {
                    0 => Some(command.picture),
                    number => self.pictures.numbered(number),
                };

                match id.filter(|id| self.pictures.get(*id).is_some()) {
                    Some(id) => {
                        self.place(&command, id);
                        self.answer(&command, id, "OK");
                    }

                    None => self.answer(&command, command.picture, "ENOENT:no such picture"),
                }
            }

            Action::Delete => self.delete(&command),
            _ => self.answer(&command, command.picture, "EINVAL:not done here"),
        }
    }

    pub fn take_picture(&mut self, done: Done) {
        let Done { command, picture } = done;

        let picture = match picture {
            Ok(picture) => picture,

            Err(error) => {
                self.answer(&command, command.picture, told(&error, command.medium));
                return;
            }
        };

        if command.action == Action::Query {
            self.answer(&command, command.picture, "OK");
            return;
        }

        if command.picture != 0 {
            self.placements
                .retain(|placement| placement.picture != command.picture);
        }

        let id = self.pictures.keep(&command, picture);

        self.placements
            .retain(|placement| self.pictures.get(placement.picture).is_some());

        if command.action == Action::TransmitAndPlace {
            self.place(&command, id);
        }

        self.answer(&command, id, "OK");
    }

    fn answer(&mut self, command: &Command, id: u32, message: &str) {
        let is_named = command.picture != 0 || command.number != 0;
        let is_told = match command.quiet {
            Quiet::Never => true,
            Quiet::OnSuccess => message != "OK",
            Quiet::Always => false,
        };

        if !is_named || !is_told {
            return;
        }

        let mut keys = format!("i={id}");

        if command.number != 0 {
            keys.push_str(&format!(",I={}", command.number));
        }

        if command.placement != 0 {
            keys.push_str(&format!(",p={}", command.placement));
        }

        self.reply(&format!("\x1b_G{keys};{message}\x1b\\"));
    }

    fn place(&mut self, command: &Command, picture: u32) {
        let Some(stored) = self.pictures.see(picture) else {
            return;
        };

        let whole = stored.size();
        let cell = self.settings.cell;
        let x = command.source_x.min(whole.width - 1);
        let y = command.source_y.min(whole.height - 1);
        let taken = |asked: u32, left: u32| if asked == 0 { left } else { asked.min(left) };

        let width = taken(command.source_width, whole.width - x);
        let height = taken(command.source_height, whole.height - y);

        let offset = PixelSize {
            width: command.offset_x.min(cell.width.get() - 1),
            height: command.offset_y.min(cell.height.get() - 1),
        };

        let columns = command.columns.min(MOST_CELLS);
        let rows = command.rows.min(MOST_CELLS);
        let scaled = |length: u32, by: u32, over: u32| {
            (u64::from(length) * u64::from(by) / u64::from(over.max(1))).max(1) as u32
        };

        let is_fitted = command.keeps_its_shape && (columns > 0) == (rows > 0);
        let size = match (columns, rows) {
            _ if is_fitted => {
                let screen = self.settings.size.in_pixels(cell);
                let room = |cells: u32, cell: u32, most: u32| {
                    if cells > 0 { cells * cell } else { most }
                };

                let across = room(columns, cell.width.get(), width.min(screen.width));
                let down = room(rows, cell.height.get(), height);

                let share = (across as f32 / width as f32).min(down as f32 / height as f32);

                PixelSize {
                    width: ((width as f32 * share) as u32).max(1),
                    height: ((height as f32 * share) as u32).max(1),
                }
            }

            (0, 0) => PixelSize { width, height },

            (columns, 0) => {
                let across = columns * cell.width.get();

                PixelSize {
                    width: across,
                    height: scaled(height, across, width),
                }
            }

            (0, rows) => {
                let down = rows * cell.height.get();

                PixelSize {
                    width: scaled(width, down, height),
                    height: down,
                }
            }

            (columns, rows) => PixelSize {
                width: columns * cell.width.get(),
                height: rows * cell.height.get(),
            },
        };

        let covered = |length: u32, offset: u32, cell: u32| {
            length.saturating_add(offset).div_ceil(cell).min(MOST_CELLS)
        };
        let columns = if columns > 0 && !is_fitted {
            columns
        } else {
            covered(size.width, offset.width, cell.width.get())
        };
        let rows = if rows > 0 && !is_fitted {
            rows
        } else {
            covered(size.height, offset.height, cell.height.get())
        };

        let at = self.cursor();
        let placement = Placement {
            picture,
            id: command.placement,
            anchor: Mark {
                line: self.first_line_on_screen() + u64::from(at.row),
                column: at.column,
            },
            on_alternate: self.is_alternate,
            by_placeholder: command.by_placeholder,
            source: Spot {
                x: x as f32,
                y: y as f32,
                width: width as f32,
                height: height as f32,
            },
            offset,
            size,
            columns,
            rows,
            depth: command.depth,
            above_zero: 0,
            scrolled_past: None,
        };

        self.placements.retain(|other| {
            other.picture != picture
                || other.id != placement.id
                || placement.id == 0 && !(other.by_placeholder && placement.by_placeholder)
        });

        if self.placements.len() == MOST_PLACEMENTS {
            self.placements.remove(0);
        }

        self.placements.push(placement);

        if !command.by_placeholder && !command.cursor_stays {
            self.go_past(if command.cursor_returns { 0 } else { columns }, rows);
        }
    }

    fn go_past(&mut self, columns: u32, rows: u32) {
        for _ in 1..rows {
            self.go_down_or_scroll();
        }

        let last = self.settings.size.columns.get() - 1;
        let cursor = &mut self.screen_mut().cursor;
        let after = u32::from(cursor.at.column) + columns;

        cursor.at.column = u16::try_from(after).unwrap_or(last).min(last);
        cursor.wraps_next = false;
    }

    fn delete(&mut self, command: &Command) {
        let which = if command.deleted == 0 {
            b'a'
        } else {
            command.deleted
        };
        let frees = which.is_ascii_uppercase();
        let first = self.first_line_on_screen();
        let rows = u64::from(self.settings.size.rows.get());
        let at = self.cursor();

        let cursor_line = first + u64::from(at.row);
        let named_line = first + u64::from(command.source_y.max(1) - 1);
        let named_column = command.source_x.max(1) - 1;
        let numbered = self.pictures.numbered(command.number);

        let covers = |placement: &Placement, line: u64, column: u32| {
            placement.lines().contains(&line) && placement.columns_covered().contains(&column)
        };
        let is_meant = |placement: &Placement| {
            let by_identity = matches!(which, b'i' | b'I' | b'n' | b'N' | b'r' | b'R');

            if !by_identity
                && (placement.by_placeholder || placement.on_alternate != self.is_alternate)
            {
                return false;
            }

            let has_the_id = command.placement == 0 || command.placement == placement.id;

            match which.to_ascii_lowercase() {
                b'a' => {
                    let lines = placement.lines();

                    *lines.end() >= first && *lines.start() < first + rows
                }

                b'i' => placement.picture == command.picture && has_the_id,
                b'n' => Some(placement.picture) == numbered && has_the_id,
                b'c' => covers(placement, cursor_line, u32::from(at.column)),
                b'p' => covers(placement, named_line, named_column),

                b'q' => {
                    covers(placement, named_line, named_column) && placement.depth == command.depth
                }

                b'x' => placement.columns_covered().contains(&named_column),
                b'y' => placement.lines().contains(&named_line),
                b'z' => placement.depth == command.depth,
                b'r' => (command.source_x..=command.source_y).contains(&placement.picture),
                _ => false,
            }
        };

        let (deleted, left): (Vec<Placement>, Vec<Placement>) = self
            .placements
            .iter()
            .partition(|placement| is_meant(placement));

        self.placements = left;

        if !frees {
            return;
        }

        let mut freed: Vec<u32> = deleted.iter().map(|placement| placement.picture).collect();

        match which {
            b'I' => freed.push(command.picture),
            b'N' => freed.extend(numbered),

            b'R' => freed.extend(
                self.pictures
                    .ids()
                    .filter(|id| (command.source_x..=command.source_y).contains(id)),
            ),

            _ => {}
        }

        for id in freed {
            if !self.placements.iter().any(|left| left.picture == id) {
                self.pictures.drop(id);
            }
        }
    }

    pub(super) fn drop_placements_on_screen(&mut self) {
        let first = self.first_line_on_screen();
        let on_alternate = self.is_alternate;

        self.placements.retain(|placement| {
            placement.by_placeholder
                || placement.on_alternate != on_alternate
                || *placement.lines().end() < first
        });
    }

    pub(super) fn move_lines(&mut self, rows: RangeInclusive<u16>, by: i64) {
        let first = self.first_line_on_screen();
        let lines = first + u64::from(*rows.start())..=first + u64::from(*rows.end());

        if self
            .selection
            .as_ref()
            .is_some_and(|selection| selection.touches(&lines))
        {
            self.selection = None;
        }

        let on_alternate = self.is_alternate;
        let start = i128::from(*lines.start());
        let end = i128::from(*lines.end());

        self.placements.retain_mut(|placement| {
            let is_within = placement.on_alternate == on_alternate
                && !placement.by_placeholder
                && ((placement.above_zero == 0 && lines.contains(&placement.anchor.line))
                    || placement.scrolled_past == Some(*lines.start()));

            if !is_within {
                return true;
            }

            let moved = i128::from(placement.anchor.line) - i128::from(placement.above_zero)
                + i128::from(by);
            let height = i128::from(placement.rows.max(1));

            if moved > end || moved + height <= start {
                return false;
            }

            if moved < 0 {
                placement.anchor.line = 0;
                placement.above_zero = (-moved) as u32;
            } else {
                placement.anchor.line = moved as u64;
                placement.above_zero = 0;
            }

            placement.scrolled_past = (moved < start).then_some(*lines.start());
            true
        });
    }

    pub(super) fn shift_lines_below(&mut self, row: u16, by: i64) {
        let below = self.first_line_on_screen() + u64::from(row);

        self.selection = None;

        for placement in &mut self.placements {
            if !placement.on_alternate && placement.anchor.line > below {
                placement.anchor.line = placement.anchor.line.saturating_add_signed(by);
                placement.scrolled_past = placement
                    .scrolled_past
                    .map(|edge| edge.saturating_add_signed(by));
            }
        }
    }

    pub(super) fn forget_what_left_the_history(&mut self) {
        if self.placements.is_empty() && self.selection.is_none() {
            return;
        }

        let first = self.history.first_line();

        self.placements.retain(|placement| {
            placement.on_alternate || placement.by_placeholder || *placement.lines().end() >= first
        });

        if self
            .selection
            .as_ref()
            .is_some_and(|selection| selection.first_line() < first)
        {
            self.selection = None;
        }
    }

    pub(super) fn placements_shown(&mut self, top: u64, into: &mut Vec<Shown>) {
        let rows = u64::from(self.settings.size.rows.get());
        let cell = self.settings.cell;

        for placement in &self.placements {
            let lines = placement.lines();
            let is_seen = !placement.by_placeholder
                && placement.on_alternate == self.is_alternate
                && *lines.end() >= top
                && *lines.start() <= top + rows;

            if !is_seen {
                continue;
            }

            let Some(stored) = self.pictures.see(placement.picture) else {
                continue;
            };

            let row = placement.anchor.line as f32 - placement.above_zero as f32 - top as f32;

            into.push(Shown {
                serial: stored.serial,
                picture: Arc::clone(&stored.picture),
                source: placement.source,
                on: Spot {
                    x: (u32::from(placement.anchor.column) * cell.width.get()
                        + placement.offset.width) as f32,
                    y: row * cell.height.get() as f32 + placement.offset.height as f32,
                    width: placement.size.width as f32,
                    height: placement.size.height as f32,
                },
                depth: placement.depth,
            });
        }
    }

    pub(super) fn placeholder_shown(
        &mut self,
        place: Place,
        count: u16,
        row: u16,
        column: u16,
    ) -> Option<Shown> {
        let placement = self.placements.iter().find(|placement| {
            placement.by_placeholder
                && placement.picture == place.picture
                && (place.placement == 0 || placement.id == place.placement)
        })?;
        let stored = self.pictures.see(place.picture)?;

        let across = self.settings.cell.width.get() as f32;
        let down = self.settings.cell.height.get() as f32;
        let Spot {
            x,
            y,
            width,
            height,
        } = placement.source;

        let room_across = placement.columns as f32 * across;
        let room_down = placement.rows as f32 * down;

        let scale = (room_across / width).min(room_down / height);
        let left = (room_across - width * scale) / 2.0;
        let top = (room_down - height * scale) / 2.0;

        let strip_left = place.column as f32 * across;
        let strip_top = place.row as f32 * down;
        let from_x = strip_left.max(left);
        let to_x = (strip_left + f32::from(count) * across).min(left + width * scale);
        let from_y = strip_top.max(top);
        let to_y = (strip_top + down).min(top + height * scale);

        if to_x <= from_x || to_y <= from_y {
            return None;
        }

        Some(Shown {
            serial: stored.serial,
            picture: Arc::clone(&stored.picture),
            source: Spot {
                x: x + (from_x - left) / scale,
                y: y + (from_y - top) / scale,
                width: (to_x - from_x) / scale,
                height: (to_y - from_y) / scale,
            },
            on: Spot {
                x: f32::from(column) * across + from_x - strip_left,
                y: f32::from(row) * down + from_y - strip_top,
                width: to_x - from_x,
                height: to_y - from_y,
            },
            depth: placement.depth,
        })
    }
}

impl Placement {
    fn lines(&self) -> RangeInclusive<u64> {
        let last = (self.anchor.line + u64::from(self.rows.max(1)) - 1)
            .saturating_sub(u64::from(self.above_zero));

        self.anchor.line..=last
    }

    fn columns_covered(&self) -> RangeInclusive<u32> {
        let first = u32::from(self.anchor.column);

        first..=first + self.columns.max(1) - 1
    }
}

const fn told(error: &Error, medium: Medium) -> &'static str {
    match (error, medium) {
        (Error::TooLarge { .. } | Error::SizeOutOfRange { .. }, _) => "EFBIG:too large",
        (_, Medium::Direct) => "EINVAL:not a picture",
        _ => "EBADF:not a picture that can be read",
    }
}
