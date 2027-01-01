mod aloud;
mod app;
mod beginning;
mod bell;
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
mod own_labels;
mod places;
mod record;
mod remote;
mod scrollback;
mod searching;
mod seeking;
mod shell;
mod stage;
mod telling;
mod transfer;
mod watching;

use std::{
    env,
    error::Error as _,
    io::{self, Read},
    path::PathBuf,
    process::ExitCode,
    sync::{Arc, OnceLock},
};

use clap::Parser;
use vibeterm_config::{Overrides, Settings, Start};
use vibeterm_font::Fonts;
use vibeterm_theme::Catalog;
use vibeterm_wayland::Wire;

use crate::{
    beginning::Making,
    cli::{Arguments, Task},
    error::{Error, Result},
    house::{House, Opening},
    joining::Launch,
    places::Places,
    record::Recorder,
    telling::{Answer, Ask, MOST_CONTROL_BYTES, Target, format_listing, format_listing_json},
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

    match task {
        Task::List { json } => {
            let door = joining::door(&places).ok_or(Error::NotRunning)?;

            match telling::ask(&door, &Ask::List)? {
                Answer::Listed(windows) => {
                    if json {
                        print!("{}", format_listing_json(&windows));
                    } else {
                        print!("{}", format_listing(&windows));
                    }

                    Ok(())
                }

                _ => Err(Error::BadAnswer),
            }
        }

        Task::OpenTab {
            window,
            tab,
            pane,
            working_directory,
            execute,
        } => {
            let folder = resolved_folder(working_directory)?;
            let target = match (window, tab, pane) {
                (Some(id), _, _) => Target::Window(id),
                (_, Some(id), _) => Target::Tab(id),
                (_, _, Some(id)) => Target::Pane(id),
                (None, None, None) => Target::Default,
            };
            let door = joining::door(&places).ok_or(Error::NotRunning)?;

            match telling::ask(
                &door,
                &Ask::OpenTab {
                    target,
                    folder,
                    execute,
                },
            )? {
                Answer::Opened(opened) => {
                    println!("{}", opened.pane);
                    Ok(())
                }

                _ => Err(Error::BadAnswer),
            }
        }

        Task::Split {
            side,
            pane,
            working_directory,
            execute,
        } => {
            let folder = resolved_folder(working_directory)?;
            let door = joining::door(&places).ok_or(Error::NotRunning)?;

            match telling::ask(
                &door,
                &Ask::Split {
                    pane,
                    side,
                    folder,
                    execute,
                },
            )? {
                Answer::Opened(opened) => {
                    println!("{}", opened.pane);
                    Ok(())
                }

                _ => Err(Error::BadAnswer),
            }
        }

        Task::Focus { window, tab, pane } => {
            let target = match (window, tab, pane) {
                (Some(id), _, _) => Target::Window(id),
                (_, Some(id), _) => Target::Tab(id),
                (_, _, Some(id)) => Target::Pane(id),
                (None, None, None) => Target::Default,
            };
            let token = env::var("XDG_ACTIVATION_TOKEN").ok();
            let door = joining::door(&places).ok_or(Error::NotRunning)?;

            match telling::ask(&door, &Ask::Focus { target, token })? {
                Answer::Done => Ok(()),
                _ => Err(Error::BadAnswer),
            }
        }

        Task::Send { pane, enter, text } => {
            let text = match text {
                Some(text) => text,
                None => read_stdin_bounded()?,
            };
            let door = joining::door(&places).ok_or(Error::NotRunning)?;

            match telling::ask(&door, &Ask::Send { pane, text, enter })? {
                Answer::Done => Ok(()),
                _ => Err(Error::BadAnswer),
            }
        }

        other => {
            let options = Overrides::said(&arguments.options)?;
            let Settings {
                config,
                strangers,
                lines_of_labels,
            } = Settings::read_under(&places.config, &options)?;

            for stranger in strangers {
                tracing::warn!("{stranger}");
            }

            for refusal in own_labels::compiled(&config.labels, &lines_of_labels).1 {
                tracing::warn!("{refusal}");
            }

            match other {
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

                Task::List { .. }
                | Task::OpenTab { .. }
                | Task::Split { .. }
                | Task::Focus { .. }
                | Task::Send { .. } => unreachable!(),
            }
        }
    }
}

fn resolved_folder(folder: Option<PathBuf>) -> Result<Option<PathBuf>> {
    let Some(folder) = folder else {
        return Ok(None);
    };
    let path = std::path::absolute(&folder).unwrap_or(folder);

    if !path.is_dir() {
        return Err(Error::NotAFolder { path });
    }

    Ok(Some(path))
}

fn read_stdin_bounded() -> Result<String> {
    let mut bytes = Vec::new();
    let limit = (MOST_CONTROL_BYTES as u64) + 1;

    io::stdin()
        .take(limit)
        .read_to_end(&mut bytes)
        .map_err(|source| Error::ReadInput { source })?;

    if bytes.len() > MOST_CONTROL_BYTES {
        return Err(Error::RequestTooLong);
    }

    String::from_utf8(bytes).map_err(|_| Error::ReadInput {
        source: io::Error::new(io::ErrorKind::InvalidData, "input is not UTF-8"),
    })
}

fn open(arguments: Arguments, places: Places) -> Result<()> {
    let is_plain = arguments.execute.is_empty()
        && arguments.working_directory.is_none()
        && arguments.app_id.is_none()
        && arguments.title.is_none()
        && arguments.size.is_none()
        && !arguments.maximized
        && !arguments.full_screen
        && arguments.options.is_empty()
        && !arguments.alone;
    let start = match (arguments.maximized, arguments.full_screen) {
        (true, _) => Some(Start::Maximized),
        (_, true) => Some(Start::FullScreen),
        (false, false) => None,
    };
    let options = Overrides::said(&arguments.options)?;

    if !arguments.alone {
        options.of_one_window()?;
    }

    options.check(&places.config)?;

    let launch = Launch::here(
        arguments.working_directory,
        arguments.execute,
        arguments.app_id,
        arguments.title,
        arguments.size,
        start,
        options,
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
