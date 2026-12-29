use std::{
    env,
    path::{Path, PathBuf},
};

use fontconfig_parser::{
    Alias, Constant, EditMode, Expression, FontConfig, Match, MatchTarget, Property, Value,
};

use crate::Hinting;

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
    pub hinting: Hinting,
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
            hinting: hinting(&said.matches),
        }
    }
}

fn hinting(matches: &[Match]) -> Hinting {
    let mut is_wanted = None;
    let mut style = None;

    for target in [MatchTarget::Pattern, MatchTarget::Font] {
        let of_every_font = matches
            .iter()
            .filter(|rule| rule.target == target && rule.tests.is_empty());

        for edit in of_every_font.flat_map(|rule| &rule.edits) {
            let is_last = matches!(edit.mode, EditMode::Append | EditMode::AppendLast);

            match &edit.value {
                Property::Hinting(Expression::Simple(Value::Bool(said)))
                    if !(is_last && is_wanted.is_some()) =>
                {
                    is_wanted = Some(*said);
                }

                Property::HintStyle(Expression::Simple(said)) if !(is_last && style.is_some()) => {
                    style = Some(!matches!(
                        said,
                        Value::Constant(Constant::Hintnone) | Value::Int(0)
                    ));
                }

                _ => {}
            }
        }
    }

    if is_wanted.unwrap_or(true) && style.unwrap_or(true) {
        Hinting::Slight
    } else {
        Hinting::None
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
    use fontconfig_parser::{
        Alias, Constant, Edit, EditMode, Expression, FontConfig, Match, MatchTarget, Property,
        Test, Value,
    };

    use super::{Preferences, hinting};
    use crate::Hinting;

    fn rule(target: MatchTarget, mode: EditMode, value: Property) -> Match {
        Match {
            target,
            tests: Vec::new(),
            edits: vec![Edit {
                mode,
                value,
                ..Edit::default()
            }],
        }
    }

    fn style(said: Constant) -> Property {
        Property::HintStyle(Expression::Simple(Value::Constant(said)))
    }

    #[test]
    fn letters_are_hinted_as_the_desktop_says() {
        let by_the_system = rule(
            MatchTarget::Pattern,
            EditMode::Append,
            style(Constant::Hintslight),
        );
        let turned_off = rule(
            MatchTarget::Font,
            EditMode::Assign,
            Property::Hinting(Expression::Simple(Value::Bool(false))),
        );
        let none = rule(
            MatchTarget::Font,
            EditMode::Assign,
            style(Constant::Hintnone),
        );
        let only_for_some = Match {
            tests: vec![Test::default()],
            ..none.clone()
        };

        assert_eq!(hinting(&[]), Hinting::Slight);
        assert_eq!(
            hinting(std::slice::from_ref(&by_the_system)),
            Hinting::Slight
        );
        assert_eq!(hinting(&[turned_off]), Hinting::None);
        assert_eq!(hinting(&[none, by_the_system]), Hinting::None);
        assert_eq!(hinting(&[only_for_some]), Hinting::Slight);
    }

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
