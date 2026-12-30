use std::{
    env,
    ffi::{OsStr, OsString},
    fs, io,
    path::{Path, PathBuf},
    process,
};

use crate::Program;

const BASH: &str = include_str!("../shells/marks.bash");
const ZSH: &str = include_str!("../shells/marks.zsh");
const BASH_STARTS_FROM: &str = "--rcfile";
const ZSH_STARTS_FROM: &str = "ZDOTDIR";
const ZSH_WOULD_START_FROM: &str = "VIBETERM_ZDOTDIR";

impl Program {
    pub fn knows_how_to_delete_words(&self) -> bool {
        let is_zsh_with_ours = self
            .environment
            .iter()
            .any(|(name, _)| name == ZSH_STARTS_FROM);
        let is_bash_with_ours = self
            .args
            .first()
            .is_some_and(|argument| argument == BASH_STARTS_FROM);

        is_zsh_with_ours || is_bash_with_ours
    }

    pub fn marking_its_prompts(
        self,
        scripts: &Path,
        environment: Option<&[(OsString, OsString)]>,
    ) -> io::Result<Self> {
        if !self.args.is_empty() {
            return Ok(self);
        }

        match self.path.file_name().and_then(OsStr::to_str) {
            Some("bash") => {
                let script = scripts.join("marks.bash");

                keep(&script, BASH)?;

                Ok(Self {
                    args: vec![BASH_STARTS_FROM.into(), script.into()],
                    ..self
                })
            }

            Some("zsh") => {
                let folder = scripts.join("zsh");

                keep(&folder.join(".zshenv"), ZSH)?;

                let started_from = match environment {
                    Some(environment) => environment
                        .iter()
                        .find(|(name, _)| name == ZSH_STARTS_FROM)
                        .map(|(_, folder)| folder.clone()),
                    None => env::var_os(ZSH_STARTS_FROM),
                };

                Ok(Self {
                    environment: started_from
                        .map(|folder| (ZSH_WOULD_START_FROM.into(), folder))
                        .into_iter()
                        .chain([(ZSH_STARTS_FROM.into(), folder.into())])
                        .collect(),
                    ..self
                })
            }

            _ => Ok(self),
        }
    }
}

fn keep(script: &Path, text: &str) -> io::Result<()> {
    if fs::read(script).is_ok_and(|kept| kept == text.as_bytes()) {
        return Ok(());
    }

    if let Some(folder) = script.parent() {
        fs::create_dir_all(folder)?;
    }

    let beside = PathBuf::from(format!("{}.{}", script.display(), process::id()));

    fs::write(&beside, text)?;
    fs::rename(beside, script)
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        num::{NonZeroU16, NonZeroU32},
        path::{Path, PathBuf},
        process,
        time::{Duration, Instant},
    };

    use vibeterm_core::{CellSize, GridSize};

    use super::{BASH, BASH_STARTS_FROM};
    use crate::{Program, Session};

    const GRID: GridSize = GridSize {
        columns: NonZeroU16::new(80).unwrap(),
        rows: NonZeroU16::new(24).unwrap(),
    };
    const CELL: CellSize = CellSize {
        width: NonZeroU32::new(8).unwrap(),
        height: NonZeroU32::new(16).unwrap(),
    };

    struct Home(PathBuf);

    impl Home {
        fn with(name: &str, file: &str, text: &str) -> Self {
            let folder = env::temp_dir().join(format!("vibeterm-{name}-{}", process::id()));

            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(file), text).unwrap();
            Self(folder)
        }

        fn said_by(&self, shell: &str, typed: &str, until: &str) -> Option<String> {
            self.said_in(shell, None, typed, until)
        }

        fn said_in(
            &self,
            shell: &str,
            folder: Option<&Path>,
            typed: &str,
            until: &str,
        ) -> Option<String> {
            let path = ["/usr/bin", "/bin"]
                .map(|folder| PathBuf::from(folder).join(shell))
                .into_iter()
                .find(|path| path.exists())?;
            let environment = [
                ("HOME".into(), self.0.clone().into()),
                ("PATH".into(), "/usr/bin:/bin".into()),
            ];

            let program = Program::shell(path)
                .marking_its_prompts(&self.0.join("scripts"), Some(&environment))
                .unwrap();
            let session = Session::start(&program, folder, Some(&environment), GRID, CELL).unwrap();
            let start = Instant::now();
            let mut said = String::new();
            let mut bytes = [0; 4096];

            session.write(typed.as_bytes()).unwrap();

            while !said.contains(until) && start.elapsed() < Duration::from_secs(10) {
                let length = session.read(&mut bytes).unwrap();

                said.push_str(&String::from_utf8_lossy(&bytes[..length]));
            }

            session.hang_up();
            Some(said)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn marks_its_prompts(shell: &str, file: &str) {
        let home = Home::with(shell, file, "PS1='mine> '\nMINE=kept\n");

        let Some(said) = home.said_by(
            shell,
            "echo $MINE; false\necho 100%\nexit\n",
            "cmdline_url=echo 100%25\x07",
        ) else {
            return;
        };

        for wanted in [
            "\x1b]133;A\x07",
            "mine> ",
            "\x1b]133;C;cmdline_url=echo $MINE%3B false\x07",
            "kept\r\n",
            "\x1b]133;D;1\x07",
            "\x1b]133;C;cmdline_url=echo 100%25\x07",
        ] {
            assert!(said.contains(wanted), "{wanted:?} is not in {said:?}");
        }
    }

    #[test]
    fn bash_marks_its_prompts_and_keeps_what_the_person_set_up() {
        marks_its_prompts("bash", ".bashrc");
    }

    #[test]
    fn zsh_marks_its_prompts_and_keeps_what_the_person_set_up() {
        marks_its_prompts("zsh", ".zshrc");
    }

    fn deletes_a_piece_of_a_path(shell: &str, file: &str) {
        const BACK: &str = "\x1b[127;5u";
        const ON: &str = "\x1b[3;5u";
        const LEFT: &str = "\x1b[D";

        for setup in ["", "set -o vi\n"] {
            let home = Home::with(&format!("words-{shell}"), file, setup);

            for (typed, left) in [
                (format!("/aa/bb-b/cc.txt{BACK}{BACK}end"), "/aa/bb-b/end"),
                (format!("one/two{}{ON}", LEFT.repeat(7)), "/two"),
            ] {
                let wanted = format!("<{left}>");

                let Some(said) = home.said_by(shell, &format!("printf '<%s>' {typed}\n"), &wanted)
                else {
                    return;
                };

                assert!(said.contains(&wanted), "{wanted:?} is not in {said:?}");
            }
        }
    }

    #[test]
    fn bash_deletes_one_piece_of_a_path_at_a_time() {
        deletes_a_piece_of_a_path("bash", ".bashrc");
    }

    #[test]
    fn zsh_deletes_one_piece_of_a_path_at_a_time() {
        deletes_a_piece_of_a_path("zsh", ".zshrc");
    }

    fn tells_a_folder_with_special_characters_whole(shell: &str, file: &str) {
        let home = Home::with(&format!("folder-{shell}"), file, "");
        let folder = home.0.join("a 100% #1?done");

        fs::create_dir_all(&folder).unwrap();

        let Some(said) = home.said_in(shell, Some(&folder), "printf '<%s>' done\nexit\n", "<done>")
        else {
            return;
        };

        let osc7 = said
            .split("\x1b]7;file://")
            .nth(1)
            .and_then(|rest| rest.split('\x07').next());
        let expected_tail = format!(
            "/{}/a 100%25 %231%3Fdone",
            home.0.file_name().unwrap().to_str().unwrap()
        );

        assert!(
            osc7.is_some_and(|address| address.ends_with(&expected_tail)),
            "expected OSC 7 ending in {expected_tail:?}, got {osc7:?} from {said:?}"
        );
    }

    #[test]
    fn bash_tells_a_folder_with_special_characters_whole() {
        tells_a_folder_with_special_characters_whole("bash", ".bashrc");
    }

    #[test]
    fn zsh_tells_a_folder_with_special_characters_whole() {
        tells_a_folder_with_special_characters_whole("zsh", ".zshrc");
    }

    #[test]
    fn another_shell_or_one_told_what_to_do_is_started_as_it_is() {
        let scripts = env::temp_dir().join("vibeterm-never-written");
        let fish = Program::shell("/usr/bin/fish".into());
        let told = Program {
            args: vec!["-c".into(), "true".into()],
            ..Program::shell("/bin/bash".into())
        };

        for program in [fish, told] {
            assert_eq!(
                program.clone().marking_its_prompts(&scripts, None).unwrap(),
                program
            );
        }

        assert!(!scripts.exists());
    }

    #[test]
    fn zsh_is_told_where_it_would_have_started_from() {
        let home = Home::with("zdotdir", "unused", "");
        let environment = [("ZDOTDIR".into(), "/of/the/person".into())];

        let program = Program::shell("/bin/zsh".into())
            .marking_its_prompts(&home.0, Some(&environment))
            .unwrap();

        assert_eq!(
            program.environment,
            [
                ("VIBETERM_ZDOTDIR".into(), "/of/the/person".into()),
                ("ZDOTDIR".into(), home.0.join("zsh").into_os_string()),
            ]
        );
    }

    #[test]
    fn bash_before_five_one_joins_prompt_command_without_syntax_errors() {
        let Some(path) = ["/usr/bin/bash", "/bin/bash"]
            .into_iter()
            .map(PathBuf::from)
            .find(|path| path.exists())
        else {
            return;
        };

        let older = BASH.replace(">= 501", ">= 99999");

        assert_ne!(older, BASH);

        for (case, setup, expected) in [
            (
                "semi",
                "PROMPT_COMMAND='printf \"[mine]\"; '\n",
                Some("[mine]"),
            ),
            (
                "newline",
                "PROMPT_COMMAND=$'printf \"[mine]\";\\n'\n",
                Some("[mine]"),
            ),
            ("amp", "PROMPT_COMMAND='true & '\n", None),
            ("blank", "PROMPT_COMMAND=' ; '\n", None),
        ] {
            let home = Home::with(&format!("older-bash-{case}"), ".bashrc", setup);
            let script = home.0.join("marks.bash");

            fs::write(&script, &older).unwrap();

            let environment = [
                ("HOME".into(), home.0.clone().into()),
                ("PATH".into(), "/usr/bin:/bin".into()),
            ];
            let program = Program {
                args: vec![BASH_STARTS_FROM.into(), script.into()],
                ..Program::shell(path.clone())
            };

            let session = Session::start(&program, None, Some(&environment), GRID, CELL).unwrap();
            let start = Instant::now();
            let mut said = String::new();
            let mut bytes = [0; 4096];

            session.write(b"echo ok\nexit\n").unwrap();

            while !said.contains("cmdline_url=exit\x07")
                && start.elapsed() < Duration::from_secs(10)
            {
                let length = session.read(&mut bytes).unwrap();

                if length == 0 {
                    break;
                }

                said.push_str(&String::from_utf8_lossy(&bytes[..length]));
            }

            session.hang_up();

            assert!(
                !said.contains("syntax error"),
                "{case}: syntax error in {said:?}"
            );
            assert!(
                said.contains("\x1b]133;A\x07"),
                "{case}: missing 133;A in {said:?}"
            );
            assert!(
                said.contains("\x1b]133;D;0\x07"),
                "{case}: missing 133;D;0 in {said:?}"
            );

            if let Some(expected) = expected {
                assert!(
                    said.contains(expected),
                    "{case}: missing {expected:?} in {said:?}"
                );
            }
        }
    }
}
