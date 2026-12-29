use std::{
    env,
    ffi::OsString,
    io,
    path::PathBuf,
    process::{Command, ExitCode, ExitStatus},
};

const SHADER: &str = "shaders/quads.slang";
const COMPILER_VARIABLE: &str = "SLANGC";
const COMPILER: &str = "slangc";
const OPTIONS: [&str; 6] = [
    "-target",
    "spirv",
    "-fvk-use-entrypoint-name",
    "-warnings-as-errors",
    "all",
    "-O2",
];

#[derive(Debug, thiserror::Error)]
enum Error {
    #[error("cargo did not say where to write")]
    NoFolder,
    #[error(
        "the Slang compiler `{}` could not be run ({source}); install shader-slang or name it in {COMPILER_VARIABLE}",
        compiler.display()
    )]
    NotRun {
        compiler: OsString,
        source: io::Error,
    },
    #[error("{SHADER} does not compile: {status}\n{said}")]
    DoesNotCompile { status: ExitStatus, said: String },
}

fn main() -> ExitCode {
    println!("cargo::rerun-if-changed={SHADER}");
    println!("cargo::rerun-if-env-changed={COMPILER_VARIABLE}");

    match compiled() {
        Ok(()) => ExitCode::SUCCESS,

        Err(error) => {
            for line in error.to_string().lines() {
                println!("cargo::error={line}");
            }

            ExitCode::FAILURE
        }
    }
}

fn compiled() -> Result<(), Error> {
    let folder = env::var_os("OUT_DIR")
        .map(PathBuf::from)
        .ok_or(Error::NoFolder)?;
    let compiler = env::var_os(COMPILER_VARIABLE).unwrap_or_else(|| COMPILER.into());

    let output = Command::new(&compiler)
        .arg(SHADER)
        .args(OPTIONS)
        .arg("-o")
        .arg(folder.join("quads.spv"))
        .output()
        .map_err(|source| Error::NotRun { compiler, source })?;

    if !output.status.success() {
        return Err(Error::DoesNotCompile {
            status: output.status,
            said: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }

    Ok(())
}
