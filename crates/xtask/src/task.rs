use xtask::{Error, Result, Tool};

pub const USAGE: &str = "\
cargo xtask <task>

  check            format check, advisories, clippy and tests: the gate before a push
  fmt              format the workspace
  audit            look the lock file up in the advisory database
  lint             clippy over every target, warnings refused
  test             every test, through nextest
  flatpak-sources  write packaging/flatpak/cargo-sources.json from Cargo.lock
  help             this list
";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Task {
    Check,
    Format,
    Audit,
    Lint,
    Test,
    FlatpakSources,
    Help,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub name: &'static str,
    pub program: &'static str,
    pub args: &'static [&'static str],
    pub needs: Option<Tool>,
}

const FORMAT: Step = Step {
    name: "format",
    program: "rust-formatter",
    args: &[],
    needs: Some(Tool::Formatter),
};
const FORMAT_CHECK: Step = Step {
    name: "format check",
    args: &["--check"],
    ..FORMAT
};
const AUDIT: Step = Step {
    name: "advisories",
    program: "cargo",
    args: &["audit"],
    needs: Some(Tool::Audit),
};
const LINT: Step = Step {
    name: "clippy",
    program: "cargo",
    args: &[
        "clippy",
        "--workspace",
        "--all-targets",
        "--",
        "-D",
        "warnings",
    ],
    needs: None,
};
const TEST: Step = Step {
    name: "tests",
    program: "cargo",
    args: &["nextest", "run", "--workspace"],
    needs: Some(Tool::Nextest),
};

impl Task {
    pub const fn steps(self) -> &'static [Step] {
        match self {
            Self::Check => &[FORMAT_CHECK, AUDIT, LINT, TEST],
            Self::Format => &[FORMAT],
            Self::Audit => &[AUDIT],
            Self::Lint => &[LINT],
            Self::Test => &[TEST],
            Self::FlatpakSources | Self::Help => &[],
        }
    }
}

pub fn parsed(words: impl IntoIterator<Item = String>) -> Result<Task> {
    let mut words = words.into_iter();

    let named = words.next().ok_or(Error::NoTask)?;

    let task = match named.as_str() {
        "check" => Task::Check,
        "fmt" => Task::Format,
        "audit" => Task::Audit,
        "lint" => Task::Lint,
        "test" => Task::Test,
        "flatpak-sources" => Task::FlatpakSources,
        "help" => Task::Help,
        _ => return Err(Error::UnknownTask { word: named }),
    };

    match words.next() {
        Some(word) => Err(Error::WordTooMany { word }),
        None => Ok(task),
    }
}

#[cfg(test)]
mod tests {
    use xtask::Error;

    use super::{Task, parsed};

    fn typed(line: &str) -> xtask::Result<Task> {
        parsed(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn a_task_is_named_by_one_word() {
        assert_eq!(typed("check").unwrap(), Task::Check);
        assert_eq!(typed("fmt").unwrap(), Task::Format);

        assert!(matches!(typed(""), Err(Error::NoTask)));
        assert!(matches!(typed("chekc"), Err(Error::UnknownTask { word }) if word == "chekc"));
        assert!(matches!(typed("lint test"), Err(Error::WordTooMany { word }) if word == "test"));
    }

    #[test]
    fn the_gate_goes_from_the_quickest_step_to_the_slowest() {
        let names: Vec<&str> = Task::Check.steps().iter().map(|step| step.name).collect();

        assert_eq!(names, ["format check", "advisories", "clippy", "tests"]);
    }
}
