use std::{ffi::OsString, path::PathBuf};

use clap::{Parser, Subcommand};
use tracing::Level;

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Subcommand)]
pub enum Task {
    #[command(about = "Say whether this machine can run vibeterm")]
    Doctor,
    #[command(about = "Print the settings in effect")]
    Config,
    #[command(about = "List the themes, the one in effect marked")]
    Themes,
    #[command(
        hide = true,
        about = "Time keys to their presentation, in a window that types"
    )]
    Latency,
}

#[cfg(test)]
mod tests {
    use clap::{CommandFactory, Parser};

    use super::Arguments;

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
}
