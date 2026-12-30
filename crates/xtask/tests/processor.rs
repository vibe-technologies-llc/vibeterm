use toml::Table;

const LOCAL_BUILDS: &str = ".cargo/config.toml";
const FOR_THIS_MACHINE: &str = "target-cpu=native";
const BASELINE: &str = "-C target-cpu=x86-64-v3";
const HANDED_ON: [&str; 2] = ["packaging/deb/build.sh", "packaging/tarball.sh"];
const SPEC: &str = "packaging/vibeterm.spec";
const FLATPAK: &str = "packaging/flatpak/org.vibeterm.Vibeterm.yml";
const PACKAGED: &str = ".github/workflows/packages.yml";

fn is_for_this_machine(config: &str) -> bool {
    let config: Table = config.parse().expect("a cargo configuration");

    config
        .get("build")
        .and_then(|build| build.get("rustflags"))
        .and_then(|flags| flags.as_array())
        .is_some_and(|flags| {
            flags.windows(2).any(|pair| {
                pair[0].as_str() == Some("-C") && pair[1].as_str() == Some(FOR_THIS_MACHINE)
            })
        })
}

fn read(path: &str) -> String {
    xtask::source::read(&crate::root().join(path)).expect("a file of the packages")
}

fn names_the_baseline(recipe: &str) -> bool {
    recipe.contains(BASELINE) && !recipe.contains(FOR_THIS_MACHINE)
}

fn spec_names_the_baseline(spec: &str) -> bool {
    spec.contains("%global rust_baseline x86-64-v3")
        && spec.contains("RUSTFLAGS=\"-C target-cpu=%{rust_baseline}\"")
}

fn under<'a>(yaml: &'a str, keys: &[&str]) -> Option<&'a str> {
    let mut held: Vec<(usize, &str)> = Vec::new();

    yaml.lines().find_map(|line| {
        let entry = line.trim_start();
        let depth = line.len() - entry.len();
        let (key, value) = entry.split_once(':')?;

        held.retain(|(above, _)| *above < depth);
        held.push((depth, key));

        let ends_here = held.len() >= keys.len()
            && held[held.len() - keys.len()..]
                .iter()
                .map(|(_, key)| key)
                .eq(keys);

        ends_here.then_some(value.trim())
    })
}

fn flatpak_names_the_baselines(manifest: &str) -> bool {
    [("x86_64", BASELINE), ("aarch64", "-C target-cpu=generic")]
        .iter()
        .all(|(arch, flags)| under(manifest, &["arch", arch, "env", "RUSTFLAGS"]) == Some(*flags))
}

#[test]
fn every_recipe_that_hands_a_build_on_names_the_processor_it_is_for() {
    for path in HANDED_ON {
        assert!(names_the_baseline(&read(path)), "{path}");
    }

    assert!(spec_names_the_baseline(&read(SPEC)), "{SPEC}");
    assert!(flatpak_names_the_baselines(&read(FLATPAK)), "{FLATPAK}");
    assert!(
        read(PACKAGED).contains("VIBETERM_CPU: x86-64-v3"),
        "{PACKAGED}"
    );
}

#[test]
fn a_recipe_that_names_no_baseline_is_told_apart() {
    assert!(!names_the_baseline("cargo build --release\n"));
    assert!(!names_the_baseline("RUSTFLAGS=\"-C target-cpu=native\"\n"));
    assert!(!spec_names_the_baseline(
        "%global rust_baseline x86-64-v3\n"
    ));
    assert!(!flatpak_names_the_baselines(
        "build-options:\n  env:\n    CARGO_HOME: /run\n"
    ));
    assert!(!flatpak_names_the_baselines(
        "arch:\n  x86_64:\n    env:\n      RUSTFLAGS: -C target-cpu=x86-64-v3\n"
    ));
}

#[test]
fn what_is_built_here_is_built_for_the_processor_here() {
    let config = xtask::source::read(&crate::root().join(LOCAL_BUILDS)).expect("the configuration");

    assert!(is_for_this_machine(&config));
}

#[test]
fn a_configuration_for_another_processor_or_for_none_is_told_apart() {
    for other in [
        "",
        "[build]\njobs = 6\n",
        "[build]\nrustflags = [\"-C\", \"target-cpu=x86-64-v3\"]\n",
    ] {
        assert!(!is_for_this_machine(other), "{other}");
    }
}
