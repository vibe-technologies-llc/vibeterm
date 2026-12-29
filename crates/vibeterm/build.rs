#[path = "src/cli.rs"]
mod cli;

use std::{env, error::Error, fs, path::PathBuf};

use clap::CommandFactory;
use clap_complete::{Shell, generate_to};
use clap_mangen::Man;

const NAME: &str = "vibeterm";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=src/cli.rs");

    let folder = PathBuf::from(env::var_os("OUT_DIR").ok_or("cargo names no OUT_DIR")?);
    let mut command = cli::Arguments::command();

    for shell in [Shell::Bash, Shell::Zsh, Shell::Fish] {
        generate_to(shell, &mut command, NAME, &folder)?;
    }

    let mut page = Vec::new();

    Man::new(command).render(&mut page)?;
    fs::write(folder.join("vibeterm.1"), page)?;

    Ok(())
}
