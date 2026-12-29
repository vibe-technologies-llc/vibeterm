use std::{
    ffi::{OsStr, OsString},
    io,
    os::{
        fd::AsFd,
        unix::{
            ffi::{OsStrExt, OsStringExt},
            process::CommandExt,
        },
    },
    path::Path,
    process::{Child, Command, Stdio},
    sync::OnceLock,
};

use crate::Program;

const MARK_OF_A_SANDBOX: &str = "/.flatpak-info";
const TO_THE_HOST: &str = "flatpak-spawn";

pub type Environment = Vec<(OsString, OsString)>;

pub fn is_sandboxed() -> bool {
    static IS_SO: OnceLock<bool> = OnceLock::new();

    *IS_SO.get_or_init(|| Path::new(MARK_OF_A_SANDBOX).exists())
}

pub fn environment_of_the_host() -> Option<&'static Environment> {
    static FOUND: OnceLock<Environment> = OnceLock::new();

    is_sandboxed().then(|| {
        FOUND.get_or_init(|| {
            let told = Command::new(TO_THE_HOST)
                .args(["--host", "env", "-0"])
                .stderr(Stdio::null())
                .output();

            match told {
                Ok(told) => read_from(&told.stdout),

                Err(error) => {
                    tracing::warn!(
                        error = &error as &dyn std::error::Error,
                        "the host does not say its environment"
                    );
                    Environment::new()
                }
            }
        })
    })
}

pub fn start_on_the_host(
    program: &Program,
    folder: Option<&Path>,
    spoken: &[(&str, &str)],
    terminal: &impl AsFd,
) -> io::Result<Child> {
    let end = || terminal.as_fd().try_clone_to_owned().map(Stdio::from);

    Command::new(TO_THE_HOST)
        .args(asked_of_the_host(program, folder, spoken))
        .stdin(end()?)
        .stdout(end()?)
        .stderr(end()?)
        .process_group(0)
        .spawn()
}

fn asked_of_the_host(
    program: &Program,
    folder: Option<&Path>,
    spoken: &[(&str, &str)],
) -> Vec<OsString> {
    let spoken = spoken
        .iter()
        .map(|(name, value)| (OsStr::new(*name), OsStr::new(*value)));
    let own = program
        .environment
        .iter()
        .map(|(name, value)| (name.as_os_str(), value.as_os_str()));

    let mut asked = vec!["--host".into(), "--watch-bus".into()];

    asked.extend(folder.map(|folder| joined(&["--directory=".as_ref(), folder.as_os_str()])));
    asked.extend(
        spoken
            .chain(own)
            .map(|(name, value)| joined(&["--env=".as_ref(), name, "=".as_ref(), value])),
    );
    asked.push(program.path.clone().into());
    asked.extend(program.args.iter().cloned());
    asked
}

fn read_from(told: &[u8]) -> Environment {
    told.split(|byte| *byte == 0)
        .filter_map(|line| {
            let end = line.iter().position(|byte| *byte == b'=')?;
            let part = |bytes: &[u8]| OsString::from_vec(bytes.to_vec());

            Some((part(&line[..end]), part(&line[end + 1..])))
        })
        .collect()
}

fn joined(parts: &[&OsStr]) -> OsString {
    let bytes: Vec<u8> = parts
        .iter()
        .flat_map(|part| part.as_bytes())
        .copied()
        .collect();

    OsString::from_vec(bytes)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{asked_of_the_host, read_from};
    use crate::Program;

    #[test]
    fn a_program_of_the_host_is_asked_for_with_its_folder_and_what_we_say_of_ourselves() {
        let program = Program {
            args: vec!["-l".into()],
            environment: vec![("ZDOTDIR".into(), "/a b".into())],
            ..Program::shell("/usr/bin/zsh".into())
        };
        let asked = asked_of_the_host(
            &program,
            Some(Path::new("/home/me/x y")),
            &[("TERM", "xterm-256color")],
        );

        assert_eq!(
            asked,
            [
                "--host",
                "--watch-bus",
                "--directory=/home/me/x y",
                "--env=TERM=xterm-256color",
                "--env=ZDOTDIR=/a b",
                "/usr/bin/zsh",
                "-l",
            ]
        );
    }

    #[test]
    fn what_the_host_says_of_itself_may_hold_lines_and_equals_signs() {
        let found = read_from(b"SHELL=/bin/zsh\0A=1=2\nx\0\0broken\0");

        assert_eq!(
            found,
            [
                ("SHELL".into(), "/bin/zsh".into()),
                ("A".into(), "1=2\nx".into())
            ]
        );
    }
}
