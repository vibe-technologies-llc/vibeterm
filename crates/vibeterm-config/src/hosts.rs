use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HostColour {
    Pink,
    Red,
    Orange,
    Gold,
    Lime,
    Green,
    Teal,
    Cyan,
    Blue,
    Indigo,
    Purple,
    Magenta,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct HostRule {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<HostColour>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub production: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Hosts(BTreeMap<String, HostRule>);

impl HostColour {
    pub const ALL: [Self; 12] = [
        Self::Pink,
        Self::Red,
        Self::Orange,
        Self::Gold,
        Self::Lime,
        Self::Green,
        Self::Teal,
        Self::Cyan,
        Self::Blue,
        Self::Indigo,
        Self::Purple,
        Self::Magenta,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Pink => "pink",
            Self::Red => "red",
            Self::Orange => "orange",
            Self::Gold => "gold",
            Self::Lime => "lime",
            Self::Green => "green",
            Self::Teal => "teal",
            Self::Cyan => "cyan",
            Self::Blue => "blue",
            Self::Indigo => "indigo",
            Self::Purple => "purple",
            Self::Magenta => "magenta",
        }
    }

    pub fn of_a_name(name: &str) -> Self {
        const START: u32 = 0x811c_9dc5;
        const PRIME: u32 = 0x0100_0193;

        let hashed = name
            .bytes()
            .map(|byte| byte.to_ascii_lowercase())
            .fold(START, |hash, byte| {
                (hash ^ u32::from(byte)).wrapping_mul(PRIME)
            });
        let hashed = hashed ^ hashed >> 15;

        Self::ALL[hashed as usize % Self::ALL.len()]
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

impl Hosts {
    pub fn iter(&self) -> impl Iterator<Item = (&str, HostRule)> {
        self.0
            .iter()
            .map(|(pattern, rule)| (pattern.as_str(), *rule))
    }

    pub fn rule_for(&self, host: &str) -> HostRule {
        let host = host.to_lowercase();
        let mut fitting: Vec<(&String, &HostRule)> = self
            .0
            .iter()
            .filter(|(pattern, _)| is_like(&host, &pattern.to_lowercase()))
            .collect();

        fitting.sort_by_key(|(pattern, _)| (!pattern.contains('*'), pattern.len()));

        fitting
            .into_iter()
            .fold(HostRule::default(), |whole, (_, rule)| HostRule {
                colour: rule.colour.or(whole.colour),
                production: rule.production.or(whole.production),
            })
    }
}

impl HostRule {
    pub fn is_production(&self) -> bool {
        self.production == Some(true)
    }

    pub fn colour_for(&self, host: &str) -> HostColour {
        self.colour.unwrap_or_else(|| {
            if self.is_production() {
                HostColour::Red
            } else {
                HostColour::of_a_name(host)
            }
        })
    }
}

fn is_like(name: &str, pattern: &str) -> bool {
    let mut parts = pattern.split('*');

    let first = parts.next().unwrap_or_default();

    let Some(mut left) = name.strip_prefix(first) else {
        return false;
    };
    let mut parts: Vec<&str> = parts.collect();

    let Some(last) = parts.pop() else {
        return left.is_empty();
    };

    for part in parts {
        match left.find(part) {
            Some(place) => left = &left[place + part.len()..],
            None => return false,
        }
    }

    left.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::{HostColour, HostRule, is_like};
    use crate::Settings;

    #[test]
    fn a_pattern_fits_from_end_to_end() {
        for (name, pattern, wanted) in [
            ("prod-1", "prod-*", true),
            ("my-prod-1", "prod-*", false),
            ("db.prod.lan", "*.prod.*", true),
            ("prod", "prod", true),
            ("prod-1", "prod", false),
            ("aa", "a*a", true),
            ("a", "a*a", false),
            ("anything", "*", true),
        ] {
            assert_eq!(is_like(name, pattern), wanted, "{name} {pattern}");
        }
    }

    #[test]
    fn the_closest_rule_wins_and_keeps_what_it_does_not_say() {
        let settings = Settings::parsed(
            "[hosts.\"prod-*\"]\ncolour = \"red\"\nproduction = true\n\n\
             [hosts.prod-test]\nproduction = false\n\n\
             [hosts.prod-9]\ncolour = \"blue\"\n",
        )
        .unwrap();

        assert_eq!(settings.strangers, []);

        let hosts = settings.config.hosts;

        assert_eq!(
            hosts.rule_for("PROD-1"),
            HostRule {
                colour: Some(HostColour::Red),
                production: Some(true),
            }
        );
        assert_eq!(
            hosts.rule_for("prod-test"),
            HostRule {
                colour: Some(HostColour::Red),
                production: Some(false),
            }
        );
        assert_eq!(hosts.rule_for("box"), HostRule::default());

        let recoloured = hosts.rule_for("prod-9");

        assert!(recoloured.is_production());
        assert_eq!(recoloured.colour_for("prod-9"), HostColour::Blue);
    }

    #[test]
    fn a_colour_is_written_as_it_is_named() {
        for colour in HostColour::ALL {
            let written = toml::Value::try_from(colour).unwrap();

            assert_eq!(written.as_str(), Some(colour.name()));
        }

        assert_eq!(HostColour::Magenta.next(), HostColour::Pink);
    }
}
