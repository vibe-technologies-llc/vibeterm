use std::path::PathBuf;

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
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::Arguments;

    #[test]
    fn the_grammar_is_sound() {
        Arguments::command().debug_assert();
    }
}
