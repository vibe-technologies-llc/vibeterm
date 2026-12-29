mod cli;
mod doctor;
mod error;
mod places;

use std::{error::Error as _, process::ExitCode};

use clap::Parser;
use vibeterm_config::Config;
use vibeterm_theme::{Catalog, DEFAULT};

use crate::{
    cli::{Arguments, Task},
    error::{Error, Result},
    places::Places,
};

fn main() -> ExitCode {
    let arguments = Arguments::parse();

    tracing_subscriber::fmt()
        .with_max_level(arguments.log)
        .with_writer(std::io::stderr)
        .init();

    match done(&arguments) {
        Ok(()) => ExitCode::SUCCESS,

        Err(error) => {
            eprintln!("vibeterm: {error}");

            let mut cause = error.source();

            while let Some(below) = cause {
                eprintln!("  because {below}");
                cause = below.source();
            }

            ExitCode::FAILURE
        }
    }
}

fn done(arguments: &Arguments) -> Result<()> {
    let places = Places::found(arguments.config.as_deref())?;
    let config = Config::read(&places.config)?;
    let themes = Catalog::with_those_in(&places.themes)?;

    for refused in &themes.refused {
        tracing::warn!(
            error = refused as &dyn std::error::Error,
            "a theme was passed over"
        );
    }

    let theme = config.theme.as_deref().unwrap_or(DEFAULT);

    match arguments.task {
        Some(Task::Config) => {
            print!("{}", toml::to_string(&config)?);
            Ok(())
        }

        Some(Task::Themes) => {
            for name in themes.names() {
                println!("{} {name}", if name == theme { '*' } else { ' ' });
            }

            Ok(())
        }

        Some(Task::Doctor) => doctor::report(&config),

        None => {
            themes.theme(theme)?;
            Err(Error::NoWindowYet)
        }
    }
}
