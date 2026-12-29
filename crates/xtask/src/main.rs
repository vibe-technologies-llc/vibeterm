mod run;
mod task;

use std::{env, error::Error as _, process::ExitCode};

use xtask::Result;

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

    if task == Task::Help {
        print!("{}", task::USAGE);
        return Ok(());
    }

    run::all(task.steps())
}
