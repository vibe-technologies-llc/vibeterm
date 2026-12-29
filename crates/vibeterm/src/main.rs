mod app;
mod cli;
mod desktop;
mod doctor;
mod drawing;
mod error;
mod layout;
mod loaded;
#[cfg(test)]
mod manual;
mod motion;
mod news;
mod places;
mod shell;
mod stage;
mod watching;

use std::{error::Error as _, process::ExitCode};

use clap::Parser;
use vibeterm_config::Settings;
use vibeterm_theme::Catalog;

use crate::{
    cli::{Arguments, Task},
    error::Result,
    places::Places,
};

pub const APP_ID: &str = "vibeterm";

fn main() -> ExitCode {
    let arguments = Arguments::parse();

    tracing_subscriber::fmt()
        .with_max_level(arguments.log)
        .with_writer(std::io::stderr)
        .init();

    match done(arguments) {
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

fn done(arguments: Arguments) -> Result<()> {
    let places = Places::found(arguments.config.as_deref())?;

    let Some(task) = arguments.task else {
        return app::run(arguments, places, false);
    };

    let Settings { config, strangers } = Settings::read(&places.config)?;

    for stranger in strangers {
        tracing::warn!("{stranger}");
    }

    match task {
        Task::Config => {
            print!("{}", toml::to_string(&config)?);
            Ok(())
        }

        Task::Themes => {
            let themes = Catalog::with_those_in(&places.themes)?;

            for refused in &themes.refused {
                tracing::warn!(
                    error = refused as &dyn std::error::Error,
                    "a theme was passed over"
                );
            }

            for name in themes.names() {
                let is_in_effect = name == config.theme.named(true);

                println!("{} {name}", if is_in_effect { '*' } else { ' ' });
            }

            Ok(())
        }

        Task::Doctor => doctor::report(&config),
        Task::Latency => app::run(arguments, places, true),
    }
}
