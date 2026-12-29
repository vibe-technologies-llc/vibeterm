mod app;
mod cli;
mod desktop;
mod doctor;
mod drawing;
mod error;
mod house;
mod joining;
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

use std::{error::Error as _, path::PathBuf, process::ExitCode, sync::Arc, thread};

use clap::Parser;
use vibeterm_config::Settings;
use vibeterm_font::Fonts;
use vibeterm_theme::Catalog;
use vibeterm_wayland::Wire;

use crate::{
    cli::{Arguments, Task},
    error::Result,
    house::{House, Opening},
    joining::Launch,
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
        return open(arguments, places);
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
        Task::Latency => live(
            places,
            None,
            Opening {
                is_measuring: true,
                ..Opening::default()
            },
        ),
    }
}

fn open(arguments: Arguments, places: Places) -> Result<()> {
    let launch = Launch::here(arguments.working_directory, arguments.execute);
    let is_a_host = launch.execute.is_empty();
    let door = joining::door(&places).filter(|_| !arguments.alone);

    if door
        .as_ref()
        .is_some_and(|door| joining::joined(door, &launch))
    {
        return Ok(());
    }

    live(places, door.filter(|_| is_a_host), launch.opening())
}

fn live(places: Places, door: Option<PathBuf>, first: Opening) -> Result<()> {
    let instance = drawing::instance_in_the_making();
    let remembered = places.fonts.clone();
    let finding = thread::spawn(move || {
        remembered.map_or_else(Fonts::installed, |file| {
            Fonts::installed_or_remembered(&file)
        })
    });
    let wire = Wire::reached()?;
    let fonts = Arc::new(finding.join().unwrap_or_default());

    let house = House::built(wire, fonts, places);

    house.open(Opening {
        instance: Some(instance),
        ..first
    });

    if let Some(door) = door.clone() {
        joining::answer_at(door, Arc::clone(&house));
    }

    let ended = house.wait_until_empty();

    if let Some(door) = door {
        let _ = std::fs::remove_file(door);
    }

    ended
}
