use std::{collections::BTreeMap, fmt};

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, MapAccess, value::MapAccessDeserializer},
};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum Pattern {
    Plain(String),
    Leading { pattern: String, address: String },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Patterns(BTreeMap<String, Pattern>);

impl Pattern {
    pub fn pattern(&self) -> &str {
        match self {
            Self::Plain(pattern) | Self::Leading { pattern, .. } => pattern,
        }
    }

    pub fn address(&self) -> Option<&str> {
        match self {
            Self::Plain(_) => None,
            Self::Leading { address, .. } => Some(address),
        }
    }
}

impl Patterns {
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Pattern)> {
        self.0
            .iter()
            .map(|(name, pattern)| (name.as_str(), pattern))
    }
}

#[derive(Deserialize)]
struct Table {
    pattern: String,
    address: Option<String>,
}

struct Said;

impl<'de> de::Visitor<'de> for Said {
    type Value = Pattern;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a pattern, or a table of `pattern` and `address`")
    }

    fn visit_str<E: de::Error>(self, pattern: &str) -> Result<Pattern, E> {
        Ok(Pattern::Plain(pattern.to_owned()))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Pattern, A::Error> {
        let Table { pattern, address } = Table::deserialize(MapAccessDeserializer::new(map))?;

        Ok(match address {
            Some(address) => Pattern::Leading { pattern, address },
            None => Pattern::Plain(pattern),
        })
    }
}

impl<'de> Deserialize<'de> for Pattern {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Said)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Change, Config, Settings};

    const SAID: &str = "[labels]\nissue = '#\\d+'\n\n[labels.ticket]\npattern = 'T-(\\d+)'\naddress = 'https://example.org/{}'\nadress = 'x'\n";

    fn told(config: &Config) -> Vec<(&str, &str, Option<&str>)> {
        config
            .labels
            .iter()
            .map(|(name, said)| (name, said.pattern(), said.address()))
            .collect()
    }

    #[test]
    fn a_label_is_a_pattern_or_a_table_with_an_address_and_is_written_as_read() {
        let settings = Settings::parsed(SAID).unwrap();

        let written = toml::to_string(&settings.config).unwrap();
        let again = Settings::parsed(&written).unwrap();

        assert_eq!(
            told(&settings.config),
            [
                ("issue", r"#\d+", None),
                ("ticket", r"T-(\d+)", Some("https://example.org/{}")),
            ]
        );
        assert_eq!(again.config, settings.config);
        assert!(Settings::parsed("[labels]\nissue = 3\n").is_err());
        assert!(Settings::parsed("[labels]\nissue = { address = 'https://a/{}' }\n").is_err());
    }

    #[test]
    fn a_key_of_a_label_nobody_knows_is_told_of_and_each_label_has_its_line() {
        let settings = Settings::parsed(SAID).unwrap();

        let strangers: Vec<&str> = settings
            .strangers
            .iter()
            .map(|stranger| stranger.key.as_str())
            .collect();

        assert_eq!(strangers, ["labels.ticket.adress"]);
        assert_eq!(settings.lines_of_labels.get("issue"), Some(&2));
        assert_eq!(settings.lines_of_labels.get("ticket"), Some(&4));
    }

    #[test]
    fn a_label_removed_takes_only_itself() {
        let without = Change::removing_an_entry("labels", "ticket")
            .made_to(SAID)
            .unwrap();

        let config = Settings::parsed(&without).unwrap().config;

        assert_eq!(told(&config), [("issue", r"#\d+", None)]);
    }
}
