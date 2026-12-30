mod aloud;
mod app;
mod beginning;
mod cli;
mod crew;
mod desktop;
mod doctor;
mod drawing;
mod elsewhere;
mod error;
mod flood;
mod folders;
mod house;
mod joining;
mod layout;
mod layouts;
mod loaded;
#[cfg(test)]
mod manual;
mod mending;
mod motion;
mod news;
mod opening;
mod places;
mod record;
mod remote;
mod scrollback;
mod searching;
mod seeking;
mod shell;
mod stage;
mod transfer;
mod watching;

use std::{
    env,
    error::Error as _,
    path::PathBuf,
    process::ExitCode,
    sync::{Arc, OnceLock},
};

use clap::Parser;
use vibeterm_config::Settings;
use vibeterm_font::Fonts;
use vibeterm_theme::Catalog;
use vibeterm_wayland::Wire;

use crate::{
    beginning::Making,
    cli::{Arguments, Task},
    error::Result,
    house::{House, Opening},
    joining::Launch,
    places::Places,
    record::Recorder,
};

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

pub fn app_id() -> &'static str {
    const APP_ID: &str = "vibeterm";
    const AS_A_FLATPAK: &str = "FLATPAK_ID";

    static FOUND: OnceLock<String> = OnceLock::new();

    FOUND.get_or_init(|| env::var(AS_A_FLATPAK).unwrap_or_else(|_| APP_ID.to_owned()))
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
            false,
            false,
            Opening {
                is_measuring: true,
                ..Opening::default()
            },
        ),
    }
}

fn open(arguments: Arguments, places: Places) -> Result<()> {
    let is_plain = arguments.execute.is_empty()
        && arguments.working_directory.is_none()
        && arguments.app_id.is_none()
        && arguments.title.is_none()
        && arguments.size.is_none()
        && !arguments.alone;
    let launch = Launch::here(
        arguments.working_directory,
        arguments.execute,
        arguments.app_id,
        arguments.title,
        arguments.size,
    );
    let is_a_host = launch.execute.is_empty();
    let door = joining::door(&places).filter(|_| !arguments.alone);

    if let Some(door) = &door
        && joining::joined(door, &launch)?
    {
        return Ok(());
    }

    live(
        places,
        door.filter(|_| is_a_host),
        !arguments.alone && is_a_host,
        is_plain,
        launch.opening(),
    )
}

fn live(
    places: Places,
    door: Option<PathBuf>,
    keeps_record: bool,
    may_restore: bool,
    first: Opening,
) -> Result<()> {
    const NEEDED_BEFORE_THE_DRIVER_IS_LOADED: usize = 7;

    vibeterm_vk::leave_out_a_layer_by(vibeterm_pty::NO_DEVICE_SELECT);
    crew::gather(NEEDED_BEFORE_THE_DRIVER_IS_LOADED);

    let making = Making::begun();
    let wire = Wire::reached(crew::set_to_boxed)?;
    let fonts = Arc::new(
        places
            .fonts
            .as_deref()
            .map_or_else(Fonts::installed, Fonts::installed_or_remembered),
    );

    let mut restored_windows = Vec::new();

    let recorder = if keeps_record
        && let Some(record_path) = record::path(&places)
        && let Some(hold) = record::held(&record_path)
    {
        let restore_on = Settings::read(&places.config)
            .ok()
            .is_some_and(|settings| settings.config.window.restore);

        if may_restore && restore_on {
            match record::read(&record_path) {
                Ok(Some(record)) => restored_windows = record.windows,
                Ok(None) => {}

                Err(error) => {
                    tracing::warn!(
                        error = &error as &dyn std::error::Error,
                        "saved windows were passed over"
                    );
                }
            }
        }

        Some(Recorder::start(record_path, hold, restore_on))
    } else {
        None
    };

    let house = House::built(wire, fonts, places, recorder);

    scrollback::remove_what_an_earlier_process_left();

    if restored_windows.is_empty() {
        house.open(Opening {
            making: Some(making),
            ..first
        });
    } else {
        let mut windows = restored_windows.into_iter();
        let environment = first.environment;
        let token = first.token;

        if let Some(window) = windows.next() {
            house.open(Opening {
                cells: Some(window.cells()),
                environment: environment.clone(),
                token,
                making: Some(making),
                restored: Some(window),
                ..Opening::default()
            });
        }

        for window in windows {
            house.open(Opening {
                cells: Some(window.cells()),
                environment: environment.clone(),
                restored: Some(window),
                ..Opening::default()
            });
        }
    }

    let door = door.and_then(|door| joining::answer_at(door, Arc::clone(&house)));

    let ended = house.wait_until_empty();

    if let Some(door) = door {
        door.close();
    }

    ended
}
