use toml::Table;

const LOCAL_BUILDS: &str = ".cargo/config.toml";
const FOR_THIS_MACHINE: &str = "target-cpu=native";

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
