use std::str;

const LONGEST_HEADER: usize = 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Action {
    #[default]
    Transmit,
    TransmitAndPlace,
    Query,
    Place,
    Delete,
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    Rgb,
    #[default]
    Rgba,
    Png,
    Sixel,
    AsItBegins,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Medium {
    #[default]
    Direct,
    File,
    TemporaryFile,
    SharedMemory,
    Raw,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quiet {
    #[default]
    Never,
    OnSuccess,
    Always,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Command {
    pub action: Action,
    pub format: Format,
    pub medium: Medium,
    pub quiet: Quiet,
    pub is_compressed: bool,
    pub goes_on: bool,
    pub width: u32,
    pub height: u32,
    pub length: u32,
    pub start: u32,
    pub picture: u32,
    pub number: u32,
    pub placement: u32,
    pub source_x: u32,
    pub source_y: u32,
    pub source_width: u32,
    pub source_height: u32,
    pub offset_x: u32,
    pub offset_y: u32,
    pub columns: u32,
    pub rows: u32,
    pub cursor_stays: bool,
    pub cursor_returns: bool,
    pub keeps_its_shape: bool,
    pub by_placeholder: bool,
    pub depth: i32,
    pub deleted: u8,
    pub payload: Vec<u8>,
}

impl Command {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let bytes = bytes.strip_prefix(b"G")?;
        let header_end = bytes
            .iter()
            .position(|byte| *byte == b';')
            .unwrap_or(bytes.len());

        let (header, payload) = bytes.split_at(header_end);

        if header.len() > LONGEST_HEADER {
            return None;
        }

        let mut command = Self {
            payload: payload.get(1..).unwrap_or_default().to_vec(),
            ..Self::default()
        };

        for pair in str::from_utf8(header).ok()?.split(',') {
            if pair.is_empty() {
                continue;
            }

            let (key, value) = pair.split_once('=')?;

            command.take(key, value)?;
        }

        Some(command)
    }

    fn take(&mut self, key: &str, value: &str) -> Option<()> {
        let letter = value.bytes().next();
        let number = || value.parse::<u32>().ok();

        match key {
            "a" => {
                self.action = match letter? {
                    b't' => Action::Transmit,
                    b'T' => Action::TransmitAndPlace,
                    b'q' => Action::Query,
                    b'p' => Action::Place,
                    b'd' => Action::Delete,
                    _ => Action::Other,
                };
            }

            "f" => {
                self.format = match number()? {
                    24 => Format::Rgb,
                    32 => Format::Rgba,
                    100 => Format::Png,
                    _ => return None,
                };
            }

            "t" => {
                self.medium = match letter? {
                    b'd' => Medium::Direct,
                    b'f' => Medium::File,
                    b't' => Medium::TemporaryFile,
                    b's' => Medium::SharedMemory,
                    _ => return None,
                };
            }

            "q" => {
                self.quiet = match number()? {
                    0 => Quiet::Never,
                    1 => Quiet::OnSuccess,
                    _ => Quiet::Always,
                };
            }

            "o" => self.is_compressed = letter? == b'z',
            "m" => self.goes_on = number()? != 0,
            "s" => self.width = number()?,
            "v" => self.height = number()?,
            "S" => self.length = number()?,
            "O" => self.start = number()?,
            "i" => self.picture = number()?,
            "I" => self.number = number()?,
            "p" => self.placement = number()?,
            "x" => self.source_x = number()?,
            "y" => self.source_y = number()?,
            "w" => self.source_width = number()?,
            "h" => self.source_height = number()?,
            "X" => self.offset_x = number()?,
            "Y" => self.offset_y = number()?,
            "c" => self.columns = number()?,
            "r" => self.rows = number()?,
            "C" => self.cursor_stays = number()? == 1,
            "U" => self.by_placeholder = number()? == 1,
            "z" => self.depth = value.parse().ok()?,
            "d" => self.deleted = letter?,
            _ => {}
        }

        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Command, Format, Medium, Quiet};

    #[test]
    fn a_command_is_read_with_what_it_leaves_out() {
        let command = Command::read(b"Ga=T,U=1,f=100,t=f,i=31,q=2,c=10,r=4,z=-1;L3RtcA==").unwrap();

        assert_eq!(
            command,
            Command {
                action: Action::TransmitAndPlace,
                by_placeholder: true,
                format: Format::Png,
                medium: Medium::File,
                quiet: Quiet::Always,
                picture: 31,
                columns: 10,
                rows: 4,
                depth: -1,
                payload: b"L3RtcA==".to_vec(),
                ..Command::default()
            }
        );
        assert_eq!(Command::read(b"G").unwrap(), Command::default());
    }

    #[test]
    fn what_is_no_command_is_passed_over() {
        for bytes in [
            b"".as_slice(),
            b"X",
            b"Ga",
            b"Gi=x",
            b"Gi=-1",
            b"Gf=7",
            b"Gt=z",
            b"Gi=99999999999",
            b"Ga=\xff",
        ] {
            assert_eq!(Command::read(bytes), None, "{bytes:?}");
        }
    }
}
