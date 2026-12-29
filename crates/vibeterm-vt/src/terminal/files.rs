use std::str;

use vibeterm_image::kitty::{Action, Command, Format, Medium, Quiet};

use super::Terminal;

const LONGEST_FILE: usize = 100 << 20;

#[derive(Clone, Debug)]
pub(super) struct Awaited(Command);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Auto,
    Cells(u32),
    Pixels(u32),
    Percent(u32),
}

impl Side {
    fn read(text: &str) -> Self {
        let number = |text: &str| text.parse::<u32>().ok().filter(|number| *number > 0);

        if let Some(pixels) = text.strip_suffix("px") {
            number(pixels).map_or(Self::Auto, Self::Pixels)
        } else if let Some(percent) = text.strip_suffix('%') {
            number(percent).map_or(Self::Auto, Self::Percent)
        } else {
            number(text).map_or(Self::Auto, Self::Cells)
        }
    }

    fn in_cells(self, cell: u32, screen: u32) -> u32 {
        match self {
            Self::Auto => 0,
            Self::Cells(cells) => cells,
            Self::Pixels(pixels) => pixels.div_ceil(cell),
            Self::Percent(percent) => (screen * percent.min(100) / 100).max(1),
        }
    }
}

impl Terminal {
    pub(super) fn take_a_sixel(&mut self, data: &[u8]) {
        self.job = Some(self.pictures.arrived_whole(Command {
            action: Action::TransmitAndPlace,
            format: Format::Sixel,
            medium: Medium::Raw,
            quiet: Quiet::Always,
            cursor_returns: true,
            payload: data.to_vec(),
            ..Command::default()
        }));
    }

    pub(super) fn take_a_file(&mut self, file: &[u8]) {
        let Some(place) = file.iter().position(|byte| *byte == b':') else {
            return;
        };

        if let Some(command) = self.file_said(&file[..place]) {
            self.job = Some(self.pictures.arrived_whole(Command {
                payload: file[place + 1..].to_vec(),
                ..command
            }));
        }
    }

    pub(super) fn await_a_file(&mut self, said: &[u8]) {
        self.file = self.file_said(said).map(Awaited);
    }

    pub(super) fn take_part_of_a_file(&mut self, part: &[u8]) {
        let is_too_long = self
            .file
            .as_ref()
            .is_some_and(|Awaited(command)| command.payload.len() + part.len() > LONGEST_FILE);

        if is_too_long {
            self.file = None;
        }

        if let Some(Awaited(command)) = &mut self.file {
            command.payload.extend_from_slice(part);
        }
    }

    pub(super) fn end_the_file(&mut self) {
        if let Some(Awaited(command)) = self.file.take() {
            self.job = Some(self.pictures.arrived_whole(command));
        }
    }

    fn file_said(&self, said: &[u8]) -> Option<Command> {
        let said = str::from_utf8(said).ok()?;
        let of = |wanted: &str| {
            said.split(';')
                .filter_map(|pair| pair.split_once('='))
                .find(|(key, _)| *key == wanted)
                .map(|(_, value)| value)
        };

        if of("inline") != Some("1") {
            return None;
        }

        let size = self.settings.size;
        let cell = self.settings.cell;
        let across = Side::read(of("width").unwrap_or_default());
        let down = Side::read(of("height").unwrap_or_default());

        Some(Command {
            action: Action::TransmitAndPlace,
            format: Format::AsItBegins,
            quiet: Quiet::Always,
            columns: across.in_cells(cell.width.get(), u32::from(size.columns.get())),
            rows: down.in_cells(cell.height.get(), u32::from(size.rows.get())),
            keeps_its_shape: of("preserveAspectRatio") != Some("0"),
            ..Command::default()
        })
    }
}
