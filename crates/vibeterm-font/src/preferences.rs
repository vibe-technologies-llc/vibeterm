use std::{
    env,
    path::{Path, PathBuf},
};

use fontconfig_parser::{Alias, FontConfig};

const SYSTEM: &str = "/etc/fonts/fonts.conf";
const FOLDERS_UNLESS_SAID: [&str; 2] = ["/usr/share/fonts", "/usr/local/share/fonts"];
const MONOSPACE: &str = "monospace";
const EMOJI: &str = "emoji";
const PROPORTIONAL: &str = "sans-serif";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    pub folders: Vec<PathBuf>,
    pub monospace: Vec<String>,
    pub emoji: Vec<String>,
    pub proportional: Vec<String>,
}

impl Preferences {
    pub fn of_the_desktop() -> Self {
        let mut said = FontConfig::default();
        let home = env::var_os("HOME").map(PathBuf::from);

        if let Some(file) = env::var_os("FONTCONFIG_FILE") {
            let _ = said.merge_config(Path::new(&file));
        } else {
            let own = env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .or_else(|| home.as_ref().map(|home| home.join(".config")));

            if let Some(own) = own {
                let _ = said.merge_config(&own.join("fontconfig/fonts.conf"));
            }

            let _ = said.merge_config(Path::new(SYSTEM));
        }

        Self::read_from(&said, home.as_deref())
    }

    fn read_from(said: &FontConfig, home: Option<&Path>) -> Self {
        let mut folders: Vec<PathBuf> = said
            .dirs
            .iter()
            .filter_map(|folder| match folder.path.strip_prefix("~") {
                Ok(within) => home.map(|home| home.join(within)),
                Err(_) => Some(folder.path.clone()),
            })
            .collect();

        if folders.is_empty() {
            folders = FOLDERS_UNLESS_SAID.map(PathBuf::from).to_vec();
        }

        Self {
            folders,
            monospace: families(&said.aliases, MONOSPACE),
            emoji: families(&said.aliases, EMOJI),
            proportional: families(&said.aliases, PROPORTIONAL),
        }
    }
}

fn families(aliases: &[Alias], wanted: &str) -> Vec<String> {
    let mut families = Vec::new();

    for alias in aliases
        .iter()
        .filter(|alias| alias.alias.eq_ignore_ascii_case(wanted))
    {
        for family in alias
            .prefer
            .iter()
            .chain(&alias.accept)
            .chain(&alias.default)
        {
            if !families.contains(family) {
                families.push(family.clone());
            }
        }
    }

    families
}

#[cfg(test)]
mod tests {
    use fontconfig_parser::{Alias, FontConfig};

    use super::Preferences;

    #[test]
    fn every_family_an_alias_lists_is_kept_in_order() {
        let alias = |prefer: &[&str], default: &[&str]| Alias {
            alias: "monospace".to_owned(),
            prefer: prefer.iter().map(|family| (*family).to_owned()).collect(),
            default: default.iter().map(|family| (*family).to_owned()).collect(),
            ..Alias::default()
        };
        let said = FontConfig {
            aliases: vec![
                alias(&["Mine"], &[]),
                alias(&["One", "Two"], &["Mine", "Last"]),
            ],
            ..FontConfig::default()
        };

        let preferences = Preferences::read_from(&said, None);

        assert_eq!(preferences.monospace, ["Mine", "One", "Two", "Last"]);
        assert!(!preferences.folders.is_empty());
    }
}
