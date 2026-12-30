use std::{
    env, fs, iter,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
};

const SCRIPT: &str = "packaging/trained.sh";
const CARGO: &str = r#"#!/bin/sh
{
    echo call
    for argument in "$@"; do
        echo "argument $argument"
    done
    printf '%s' "${CARGO_ENCODED_RUSTFLAGS:-}" | tr '\037' '\n' | sed 's/^/flag /'
    echo
} >>"$HEARD"

while [ $# -gt 0 ]; do
    if [ "$1" = --target-dir ]; then
        mkdir -p "$2/release/examples"
        printf '#!/bin/sh\n' >"$2/release/examples/training"
        chmod +x "$2/release/examples/training"
    fi
    shift
done
"#;
const RUSTC: &str = r#"#!/bin/sh
if [ "$1" = -vV ]; then
    echo "host: any"
    echo "LLVM version: 22.0.0"
else
    echo /nowhere
fi
"#;
const PROFDATA: &str = r#"#!/bin/sh
if [ "$1" = --version ]; then
    echo "LLVM version 22.0.0"
fi
"#;

struct Call {
    arguments: Vec<String>,
    flags: Vec<String>,
}

struct Stubbed {
    folder: PathBuf,
}

impl Stubbed {
    fn new(name: &str) -> Self {
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("trained")
            .join(name)
            .join("a folder with  spaces");

        if folder.exists() {
            fs::remove_dir_all(&folder).expect("an earlier run's folder");
        }

        fs::create_dir_all(folder.join("packaging")).expect("a folder");
        fs::create_dir_all(folder.join("stubs")).expect("a folder");
        fs::copy(crate::root().join(SCRIPT), folder.join(SCRIPT)).expect("the script");

        for (name, text) in [
            ("cargo", CARGO),
            ("rustc", RUSTC),
            ("llvm-profdata", PROFDATA),
        ] {
            written_to_be_run(&folder.join("stubs").join(name), text);
        }

        Self { folder }
    }

    fn calls(&self, command: &[&str], environment: &[(&str, &str)]) -> Vec<Call> {
        let heard = self.folder.join("heard");
        let stubs = self.folder.join("stubs");
        let inherited = env::var_os("PATH").unwrap_or_default();

        let path = env::join_paths(iter::once(stubs.clone()).chain(env::split_paths(&inherited)))
            .expect("a path to search");

        let status = Command::new("sh")
            .arg(self.folder.join(SCRIPT))
            .args(command)
            .current_dir(&self.folder)
            .env_clear()
            .env("PATH", path)
            .env("HEARD", &heard)
            .env("LLVM_PROFDATA", stubs.join("llvm-profdata"))
            .envs(environment.iter().copied())
            .status()
            .expect("a shell");

        assert!(status.success());

        let heard = fs::read_to_string(heard).expect("what cargo was given");

        heard
            .split("call\n")
            .skip(1)
            .map(|call| {
                let said = |kind: &str| {
                    call.lines()
                        .filter_map(|line| line.strip_prefix(kind))
                        .map(str::to_owned)
                        .collect()
                };

                Call {
                    arguments: said("argument "),
                    flags: said("flag "),
                }
            })
            .collect()
    }

    fn built(&self) -> PathBuf {
        self.folder.join("target").join("measured")
    }
}

fn written_to_be_run(path: &Path, text: &str) {
    fs::write(path, text).expect("a stub");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("a runnable stub");
}

#[test]
fn a_folder_with_a_space_in_its_name_is_passed_to_cargo_whole() {
    let stubbed = Stubbed::new("space");
    let built = stubbed.built();

    let calls = stubbed.calls(&["cargo", "build"], &[("RUSTFLAGS", " -C  opt-level=3 ")]);

    assert_eq!(calls.len(), 2);
    assert_eq!(
        calls[0].flags,
        [
            "-C",
            "opt-level=3",
            "-C",
            &format!("profile-generate={}", built.join("seen").display()),
        ]
    );
    assert_eq!(
        calls[1].flags,
        [
            "-C",
            "opt-level=3",
            "-C",
            &format!("profile-use={}", built.join("seen.profdata").display()),
        ]
    );
}

#[test]
fn flags_already_encoded_are_taken_over_before_those_in_words() {
    let stubbed = Stubbed::new("encoded");

    let calls = stubbed.calls(
        &["cargo", "build"],
        &[
            ("CARGO_ENCODED_RUSTFLAGS", "--cfg\u{1f}a=\"b c\""),
            ("RUSTFLAGS", "-C opt-level=0"),
        ],
    );

    for call in calls {
        assert_eq!(call.flags[..3], ["--cfg", "a=\"b c\"", "-C"]);
        assert_eq!(call.flags.len(), 4);
    }
}

struct Told {
    name: &'static str,
    command: &'static [&'static str],
    offline_variable: Option<&'static str>,
    is_offline: bool,
}

const fn told(
    name: &'static str,
    command: &'static [&'static str],
    offline_variable: Option<&'static str>,
    is_offline: bool,
) -> Told {
    Told {
        name,
        command,
        offline_variable,
        is_offline,
    }
}

#[test]
fn a_build_told_to_stay_offline_trains_offline() {
    let builds = [
        told("offline", &["cargo", "build", "--offline"], None, true),
        told("frozen", &["cargo", "build", "--frozen"], None, true),
        told("variable", &["cargo", "build"], Some("true"), true),
        told("online", &["cargo", "build"], Some("false"), false),
        told(
            "passed-on",
            &["cargo", "run", "--", "--offline"],
            None,
            false,
        ),
    ];

    for build in builds {
        let environment: Vec<(&str, &str)> = build
            .offline_variable
            .map(|value| ("CARGO_NET_OFFLINE", value))
            .into_iter()
            .collect();

        let calls = Stubbed::new(build.name).calls(build.command, &environment);

        let trains_offline = calls[0]
            .arguments
            .iter()
            .any(|argument| argument == "--offline");

        assert_eq!(trains_offline, build.is_offline, "{}", build.name);
        assert_eq!(calls[1].arguments, build.command[1..], "{}", build.name);
    }
}
