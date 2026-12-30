mod run;
mod task;

use std::{env, error::Error as _, path::Path, process::ExitCode};

use xtask::{Result, flatpak};

use crate::task::Task;

fn main() -> ExitCode {
    match done() {
        Ok(()) => ExitCode::SUCCESS,

        Err(error) => {
            eprintln!("xtask: {error}");

            let mut cause = error.source();

            while let Some(below) = cause {
                eprintln!("  because {below}");
                cause = below.source();
            }

            ExitCode::FAILURE
        }
    }
}

fn done() -> Result<()> {
    let task = task::parsed(env::args().skip(1))?;

    match task {
        Task::Help => {
            print!("{}", task::USAGE);
            Ok(())
        }

        Task::FlatpakSources => {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let written = flatpak::write_sources(&root)?;

            println!("wrote {}", written.display());
            Ok(())
        }

        _ => run::all(task.steps()),
    }
}
