use toml::Value;
use vibeterm_config::{Action, Config, HostColour, MenuItem};

const PAGE: &str = include_str!("../../../packaging/vibeterm-config.5");
const LEFT_OUT_UNLESS_SAID: [&str; 7] = [
    "family",
    "bold",
    "italic",
    "bold-italic",
    "gpu",
    "shell",
    "editor",
];

fn is_on_the_page(name: &str) -> bool {
    let written = name.replace('-', "\\-");

    PAGE.lines().any(|line| {
        line.strip_prefix(".B ")
            .or_else(|| line.strip_prefix(".BR "))
            .and_then(|rest| rest.split(' ').next())
            == Some(written.as_str())
    })
}

#[test]
fn the_manual_of_the_settings_names_every_key_and_action() {
    let Ok(Value::Table(settings)) = Value::try_from(Config::default()) else {
        panic!("the settings are a table");
    };
    let mut names: Vec<String> = LEFT_OUT_UNLESS_SAID.map(str::to_owned).to_vec();

    for (name, value) in settings {
        match value {
            Value::Table(within) => {
                assert!(PAGE.contains(&format!(".SS [{name}]")), "[{name}]");

                names.extend(within.into_iter().map(|(name, _)| name));
            }

            _ => names.push(name),
        }
    }

    names.extend(Action::ALL.iter().map(|action| action.name().to_owned()));
    names.extend(MenuItem::ALL.iter().map(|item| item.name().to_owned()));
    names.extend(HostColour::ALL.map(|colour| colour.name().to_owned()));
    names.extend(["colour", "production"].map(str::to_owned));

    for name in names {
        assert!(is_on_the_page(&name), "{name} is not in the manual");
    }
}
