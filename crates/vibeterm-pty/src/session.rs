use std::{
    env,
    ffi::OsString,
    io::{Read, Write},
    path::PathBuf,
    process::Child,
};

use pty_process::{
    Size,
    blocking::{Command, Pty},
};
use rustix::io::Errno;
use vibeterm_core::{CellSize, GridSize};

use crate::{Error, Result};

const SHELL_VARIABLE: &str = "SHELL";
const SHELL_UNLESS_SAID: &str = "/bin/sh";
const SPOKEN: [(&str, &str); 4] = [
    ("TERM", "xterm-256color"),
    ("COLORTERM", "truecolor"),
    ("TERM_PROGRAM", "vibeterm"),
    ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION")),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub path: PathBuf,
    pub args: Vec<OsString>,
}

impl Program {
    pub fn shell_of_this_person() -> Self {
        Self {
            path: env::var_os(SHELL_VARIABLE)
                .filter(|shell| !shell.is_empty())
                .map_or_else(|| PathBuf::from(SHELL_UNLESS_SAID), PathBuf::from),
            args: Vec::new(),
        }
    }
}

pub struct Session {
    pty: Pty,
    pub child: Child,
}

impl Session {
    pub fn start(program: &Program, grid: GridSize, cell: CellSize) -> Result<Self> {
        let (pty, terminal) =
            pty_process::blocking::open().map_err(|source| Error::Open { source })?;

        pty.resize(told(grid, cell))
            .map_err(|source| Error::Resize { source })?;

        let child = Command::new(&program.path)
            .args(&program.args)
            .envs(SPOKEN)
            .spawn(terminal)
            .map_err(|source| Error::Start {
                program: program.path.clone(),
                source,
            })?;

        Ok(Self { pty, child })
    }

    pub fn resize(&self, grid: GridSize, cell: CellSize) -> Result<()> {
        self.pty
            .resize(told(grid, cell))
            .map_err(|source| Error::Resize { source })
    }

    pub fn read(&self, into: &mut [u8]) -> Result<usize> {
        match (&self.pty).read(into) {
            Err(source) if is_the_end(&source) => Ok(0),
            read => read.map_err(|source| Error::Read { source }),
        }
    }

    pub fn write(&self, bytes: &[u8]) -> Result<()> {
        (&self.pty)
            .write_all(bytes)
            .map_err(|source| Error::Write { source })
    }
}

fn is_the_end(error: &std::io::Error) -> bool {
    error.raw_os_error() == Some(Errno::IO.raw_os_error())
}

fn told(grid: GridSize, cell: CellSize) -> Size {
    let pixels = grid.in_pixels(cell);
    let clamped = |length| u16::try_from(length).unwrap_or(u16::MAX);

    Size::new_with_pixel(
        grid.rows.get(),
        grid.columns.get(),
        clamped(pixels.width),
        clamped(pixels.height),
    )
}

#[cfg(test)]
mod tests {
    use std::{num::NonZeroU32, path::PathBuf};

    use vibeterm_core::{CellSize, GridSize};

    use super::{Program, Session};
    use crate::Error;

    const CELL: CellSize = CellSize {
        width: NonZeroU32::new(9).unwrap(),
        height: NonZeroU32::new(20).unwrap(),
    };

    fn started(script: &str) -> Session {
        let program = Program {
            path: PathBuf::from("/bin/sh"),
            args: vec!["-c".into(), script.into()],
        };

        Session::start(&program, GridSize::CLASSIC, CELL).unwrap()
    }

    fn all_it_wrote(session: &Session) -> String {
        let mut written = Vec::new();
        let mut buffer = [0; 256];

        loop {
            match session.read(&mut buffer).unwrap() {
                0 => return String::from_utf8(written).unwrap(),
                length => written.extend_from_slice(&buffer[..length]),
            }
        }
    }

    #[test]
    fn a_program_is_told_the_size_and_what_it_runs_in() {
        let session = started("stty size; echo $TERM $COLORTERM $TERM_PROGRAM");

        assert_eq!(
            all_it_wrote(&session),
            "24 80\r\nxterm-256color truecolor vibeterm\r\n"
        );
    }

    #[test]
    fn what_is_typed_reaches_the_program() {
        let session = started("stty -echo; echo ready; read word; echo got $word");
        let mut greeting = [0; 7];
        let mut read = 0;

        while read < greeting.len() {
            read += session.read(&mut greeting[read..]).unwrap();
        }

        session.write(b"mauve\n").unwrap();

        assert_eq!(&greeting, b"ready\r\n");
        assert_eq!(all_it_wrote(&session), "got mauve\r\n");
    }

    #[test]
    fn a_program_that_is_not_there_is_named() {
        let nowhere = Program {
            path: PathBuf::from("/nowhere/shell"),
            args: Vec::new(),
        };

        assert!(matches!(
            Session::start(&nowhere, GridSize::CLASSIC, CELL).map(|_| ()),
            Err(Error::Start { program, .. }) if program == nowhere.path
        ));
    }
}
