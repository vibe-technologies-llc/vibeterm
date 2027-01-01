use std::{ffi::OsString, fmt, num::NonZeroU16, path::PathBuf, str::FromStr};

use clap::{ArgGroup, Parser, Subcommand, ValueEnum};
use tracing::Level;

const LEAST_COLUMNS: u16 = 2;
const LEAST_ROWS: u16 = 1;
const MOST_CELLS: u16 = 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    pub columns: NonZeroU16,
    pub rows: NonZeroU16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BadCells {
    Shape { given: String },
    ColumnsOutOfRange { columns: u16 },
    RowsOutOfRange { rows: u16 },
}

impl fmt::Display for Cells {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.columns, self.rows)
    }
}

impl fmt::Display for BadCells {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape { given } => write!(
                f,
                "{given:?} is not a size in cells; write COLUMNSxROWS, as 120x36"
            ),

            Self::ColumnsOutOfRange { columns } => write!(
                f,
                "{columns} columns is outside {LEAST_COLUMNS} to {MOST_CELLS}"
            ),

            Self::RowsOutOfRange { rows } => {
                write!(f, "{rows} rows is outside {LEAST_ROWS} to {MOST_CELLS}")
            }
        }
    }
}

impl std::error::Error for BadCells {}

impl FromStr for Cells {
    type Err = BadCells;

    fn from_str(given: &str) -> Result<Self, Self::Err> {
        let shape = || BadCells::Shape {
            given: given.to_owned(),
        };
        let (columns, rows) = given.split_once('x').ok_or_else(shape)?;

        if !columns.bytes().all(|byte| byte.is_ascii_digit())
            || !rows.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(shape());
        }

        let columns: u16 = columns.parse().map_err(|_| shape())?;
        let rows: u16 = rows.parse().map_err(|_| shape())?;

        let columns = NonZeroU16::new(columns)
            .filter(|_| (LEAST_COLUMNS..=MOST_CELLS).contains(&columns))
            .ok_or(BadCells::ColumnsOutOfRange { columns })?;
        let rows = NonZeroU16::new(rows)
            .filter(|_| (LEAST_ROWS..=MOST_CELLS).contains(&rows))
            .ok_or(BadCells::RowsOutOfRange { rows })?;

        Ok(Self { columns, rows })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum SplitSide {
    Left,
    #[default]
    Right,
    Up,
    Down,
}

#[derive(Debug, Parser)]
#[command(name = "vibeterm", version, about = "A Vulkan terminal for Wayland")]
pub struct Arguments {
    #[arg(
        long,
        value_name = "FILE",
        help = "Read the settings from FILE",
        global = true
    )]
    pub config: Option<PathBuf>,
    #[arg(
        long,
        value_name = "LEVEL",
        default_value_t = Level::WARN,
        help = "Log at error, warn, info, debug or trace",
        global = true
    )]
    pub log: Level,
    #[arg(long, value_name = "FOLDER", help = "Start in FOLDER")]
    pub working_directory: Option<PathBuf>,
    #[arg(long, value_name = "ID", help = "Set the window's Wayland app id")]
    pub app_id: Option<String>,
    #[arg(long, value_name = "TITLE", help = "Set a fixed title for the window")]
    pub title: Option<String>,
    #[arg(
        long,
        value_name = "COLUMNSxROWS",
        help = "Open the window at COLUMNSxROWS cells, as 120x36"
    )]
    pub size: Option<Cells>,
    #[arg(
        long,
        conflicts_with = "full_screen",
        help = "Open the window maximized"
    )]
    pub maximized: bool,
    #[arg(long, help = "Open the window full screen")]
    pub full_screen: bool,
    #[arg(
        short = 'o',
        long = "option",
        value_name = "SECTION.KEY=VALUE",
        help = "Set one setting for this window alone; may be given several times"
    )]
    pub options: Vec<String>,
    #[arg(
        long,
        help = "Run in a process of its own, whose windows share no tabs with others"
    )]
    pub alone: bool,
    #[arg(
        short = 'e',
        long = "execute",
        value_name = "PROGRAM",
        num_args = 1..,
        allow_hyphen_values = true,
        trailing_var_arg = true,
        help = "Run PROGRAM with its arguments instead of a shell; everything after this is its own"
    )]
    pub execute: Vec<OsString>,
    #[command(subcommand)]
    pub task: Option<Task>,
}

#[derive(Clone, Debug, PartialEq, Eq, Subcommand)]
pub enum Task {
    #[command(about = "Say whether this machine can run vibeterm")]
    Doctor,
    #[command(about = "Print the settings in effect")]
    Config,
    #[command(about = "List the themes, the one in effect marked")]
    Themes,
    #[command(about = "List open windows, tabs and panes in a running vibeterm")]
    List {
        #[arg(long, help = "Print as JSON")]
        json: bool,
    },
    #[command(about = "Open a tab in a running vibeterm")]
    OpenTab {
        #[arg(
            long,
            value_name = "ID",
            conflicts_with_all = ["tab", "pane"],
            help = "Open the tab in window ID"
        )]
        window: Option<u64>,
        #[arg(
            long,
            value_name = "ID",
            conflicts_with_all = ["window", "pane"],
            help = "Open the tab in the window of tab ID"
        )]
        tab: Option<u64>,
        #[arg(
            long,
            value_name = "ID",
            conflicts_with_all = ["window", "tab"],
            help = "Open the tab in the window of pane ID"
        )]
        pane: Option<u64>,
        #[arg(long, value_name = "FOLDER", help = "Start in FOLDER")]
        working_directory: Option<PathBuf>,
        #[arg(
            short = 'e',
            long = "execute",
            value_name = "PROGRAM",
            num_args = 1..,
            allow_hyphen_values = true,
            trailing_var_arg = true,
            help = "Run PROGRAM with its arguments instead of a shell; everything after this is its own"
        )]
        execute: Vec<OsString>,
    },
    #[command(about = "Split a pane in a running vibeterm")]
    Split {
        #[arg(
            long,
            value_enum,
            default_value_t = SplitSide::Right,
            help = "Side on which to place the new pane"
        )]
        side: SplitSide,
        #[arg(
            long,
            value_name = "ID",
            help = "Split pane ID instead of the focused pane"
        )]
        pane: Option<u64>,
        #[arg(long, value_name = "FOLDER", help = "Start in FOLDER")]
        working_directory: Option<PathBuf>,
        #[arg(
            short = 'e',
            long = "execute",
            value_name = "PROGRAM",
            num_args = 1..,
            allow_hyphen_values = true,
            trailing_var_arg = true,
            help = "Run PROGRAM with its arguments instead of a shell; everything after this is its own"
        )]
        execute: Vec<OsString>,
    },
    #[command(
        about = "Go to a window, tab or pane in a running vibeterm",
        group = ArgGroup::new("target").required(true)
    )]
    Focus {
        #[arg(long, value_name = "ID", group = "target", help = "Go to window ID")]
        window: Option<u64>,
        #[arg(long, value_name = "ID", group = "target", help = "Go to tab ID")]
        tab: Option<u64>,
        #[arg(long, value_name = "ID", group = "target", help = "Go to pane ID")]
        pane: Option<u64>,
    },
    #[command(about = "Send text to a pane in a running vibeterm")]
    Send {
        #[arg(
            long,
            value_name = "ID",
            help = "Send text to pane ID instead of the focused pane"
        )]
        pane: Option<u64>,
        #[arg(long, help = "Press Enter after the text")]
        enter: bool,
        #[arg(
            value_name = "TEXT",
            help = "Text to send; reads standard input when omitted"
        )]
        text: Option<String>,
    },
    #[command(
        hide = true,
        about = "Time keys to their presentation, in a window that types"
    )]
    Latency,
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU16;

    use clap::{CommandFactory, Parser};

    use super::{Arguments, BadCells, Cells, SplitSide, Task};

    #[test]
    fn the_grammar_is_sound() {
        Arguments::command().debug_assert();
    }

    #[test]
    fn all_that_follows_the_program_is_its_own() {
        let arguments = Arguments::parse_from([
            "vibeterm",
            "--working-directory",
            "/tmp",
            "-e",
            "ssh",
            "-p",
            "22",
            "--log",
            "host",
        ]);

        assert_eq!(arguments.execute, ["ssh", "-p", "22", "--log", "host"]);
        assert_eq!(arguments.working_directory, Some("/tmp".into()));
        assert_eq!(arguments.task, None);
    }

    #[test]
    fn window_options_are_accepted() {
        let arguments = Arguments::parse_from([
            "vibeterm",
            "--app-id",
            "org.example.term",
            "--title",
            "Notes",
            "--size",
            "120x36",
        ]);

        assert_eq!(arguments.app_id.as_deref(), Some("org.example.term"));
        assert_eq!(arguments.title.as_deref(), Some("Notes"));
        assert_eq!(
            arguments.size,
            Some(Cells {
                columns: NonZeroU16::new(120).unwrap(),
                rows: NonZeroU16::new(36).unwrap(),
            })
        );
    }

    #[test]
    fn a_window_starts_maximized_or_full_screen_and_not_both() {
        let said = |arguments: &[&str]| {
            Arguments::try_parse_from(["vibeterm"].iter().chain(arguments))
                .map(|arguments| (arguments.maximized, arguments.full_screen))
        };

        assert_eq!(said(&[]).unwrap(), (false, false));
        assert_eq!(said(&["--maximized"]).unwrap(), (true, false));
        assert_eq!(said(&["--full-screen"]).unwrap(), (false, true));
        assert!(said(&["--maximized", "--full-screen"]).is_err());
    }

    #[test]
    fn options_are_taken_one_by_one_and_not_from_what_a_program_is_given() {
        let arguments = Arguments::parse_from([
            "vibeterm",
            "-o",
            "theme=nord",
            "--option",
            "font.size=14",
            "-e",
            "cc",
            "-o",
            "out",
        ]);

        assert_eq!(arguments.options, ["theme=nord", "font.size=14"]);
        assert_eq!(arguments.execute, ["cc", "-o", "out"]);
    }

    #[test]
    fn remote_control_subcommands_parse_their_options() {
        let list = Arguments::parse_from(["vibeterm", "list", "--json"]);

        assert_eq!(list.task, Some(Task::List { json: true }));

        let open_tab = Arguments::parse_from([
            "vibeterm",
            "open-tab",
            "--window",
            "2",
            "--working-directory",
            "/tmp",
            "-e",
            "sh",
            "-c",
            "echo hi",
        ]);

        assert_eq!(
            open_tab.task,
            Some(Task::OpenTab {
                window: Some(2),
                tab: None,
                pane: None,
                working_directory: Some("/tmp".into()),
                execute: vec!["sh".into(), "-c".into(), "echo hi".into()],
            })
        );

        let split = Arguments::parse_from(["vibeterm", "split", "--side", "down", "--pane", "5"]);

        assert_eq!(
            split.task,
            Some(Task::Split {
                side: SplitSide::Down,
                pane: Some(5),
                working_directory: None,
                execute: Vec::new(),
            })
        );

        let focus = Arguments::parse_from(["vibeterm", "focus", "--tab", "3"]);

        assert_eq!(
            focus.task,
            Some(Task::Focus {
                window: None,
                tab: Some(3),
                pane: None,
            })
        );

        assert!(Arguments::try_parse_from(["vibeterm", "focus"]).is_err());
        assert!(
            Arguments::try_parse_from(["vibeterm", "focus", "--tab", "1", "--pane", "2"]).is_err()
        );

        let send = Arguments::parse_from(["vibeterm", "send", "--pane", "7", "--enter", "echo ok"]);

        assert_eq!(
            send.task,
            Some(Task::Send {
                pane: Some(7),
                enter: true,
                text: Some("echo ok".to_owned()),
            })
        );
    }

    #[test]
    fn sizes_inside_the_bounds_parse_and_those_outside_are_refused() {
        assert_eq!(
            "2x1".parse::<Cells>(),
            Ok(Cells {
                columns: NonZeroU16::new(2).unwrap(),
                rows: NonZeroU16::new(1).unwrap(),
            })
        );
        assert_eq!(
            "1000x1000".parse::<Cells>(),
            Ok(Cells {
                columns: NonZeroU16::new(1000).unwrap(),
                rows: NonZeroU16::new(1000).unwrap(),
            })
        );
        assert_eq!(
            "1x10".parse::<Cells>(),
            Err(BadCells::ColumnsOutOfRange { columns: 1 })
        );
        assert_eq!(
            "1001x10".parse::<Cells>(),
            Err(BadCells::ColumnsOutOfRange { columns: 1001 })
        );
        assert_eq!(
            "10x0".parse::<Cells>(),
            Err(BadCells::RowsOutOfRange { rows: 0 })
        );
        assert_eq!(
            "10x1001".parse::<Cells>(),
            Err(BadCells::RowsOutOfRange { rows: 1001 })
        );

        for malformed in ["", "120", "120x", "x36", "120x36x1", "120X36", "+10x10"] {
            assert_eq!(
                malformed.parse::<Cells>(),
                Err(BadCells::Shape {
                    given: malformed.to_owned(),
                }),
                "{malformed}"
            );
        }
    }
}
