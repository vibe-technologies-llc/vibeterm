use std::{
    io,
    process::{Command, Stdio},
};

use xtask::{Error, Result, Tool};

use crate::task::Step;

pub fn all(steps: &[Step]) -> Result<()> {
    for tool in steps.iter().filter_map(|step| step.needs) {
        installed(tool)?;
    }

    for step in steps {
        println!("== {}", step.name);

        let status = Command::new(step.program)
            .args(step.args)
            .status()
            .map_err(|source| Error::Spawn {
                program: step.program,
                source,
            })?;

        if !status.success() {
            return Err(Error::StepFailed {
                step: step.name,
                code: status.code(),
            });
        }
    }

    Ok(())
}

fn installed(tool: Tool) -> Result<()> {
    let (program, args): (_, &[&str]) = match tool {
        Tool::Formatter => ("rust-formatter", &["--version"]),
        Tool::Audit => ("cargo", &["audit", "--version"]),
        Tool::Nextest => ("cargo", &["nextest", "--version"]),
    };

    let answered = Command::new(program)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    match answered {
        Ok(status) if status.success() => Ok(()),
        Ok(_) => Err(Error::ToolMissing { tool }),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Err(Error::ToolMissing { tool }),
        Err(source) => Err(Error::Spawn { program, source }),
    }
}
