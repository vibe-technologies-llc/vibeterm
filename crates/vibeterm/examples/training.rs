use std::{env, io, path::Path, process::ExitCode};

#[path = "../../vibeterm-render/benches/frames.rs"]
mod frames;
#[path = "../../vibeterm-vt/benches/keeping.rs"]
mod keeping;
#[path = "../../vibeterm-vt/benches/parsing.rs"]
mod parsing;
#[path = "../../vibeterm-vt/benches/picturing.rs"]
mod picturing;

fn main() -> io::Result<ExitCode> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");

    env::set_current_dir(crates.join("vibeterm-vt"))?;

    if !frames::can_draw() {
        eprintln!("there is no Vulkan device or no font to train the drawing with");
        return Ok(ExitCode::FAILURE);
    }

    parsing::main();
    keeping::main();
    picturing::main();
    frames::main();
    Ok(ExitCode::SUCCESS)
}
