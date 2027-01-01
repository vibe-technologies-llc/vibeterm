use std::{collections::BTreeMap, fmt, sync::Arc};

use vibeterm_config::Patterns;
use vibeterm_vt::{MOST_OWN_PATTERNS, OwnPattern, OwnPatterns, Unfit};

use crate::opening::address_to_look_up;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    name: String,
    why: Why,
    line: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    Unfit(Unfit),
    AddressNotOfTheWeb,
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = &self.name;

        match self.why {
            Why::Unfit(unfit) => {
                write!(formatter, "the label `{name}` is passed over: ")?;

                match unfit {
                    Unfit::NotAPattern => formatter.write_str("its pattern is not one"),
                    Unfit::TooLarge => formatter.write_str("its pattern is too large"),

                    Unfit::MatchesNothing => {
                        formatter.write_str("its pattern matches nothing at all")
                    }

                    Unfit::PastTheMost => {
                        write!(formatter, "there are more than {MOST_OWN_PATTERNS}")
                    }
                }?;
            }

            Why::AddressNotOfTheWeb => write!(
                formatter,
                "the label `{name}` opens nothing: its address is no http or https one with {{}} in it"
            )?,
        }

        match self.line {
            Some(line) => write!(formatter, " (line {line})"),
            None => Ok(()),
        }
    }
}

pub fn compiled(
    said: &Patterns,
    lines: &BTreeMap<String, usize>,
) -> (Arc<OwnPatterns>, Vec<Refusal>) {
    let refusal = |name: &str, why: Why| Refusal {
        name: name.to_owned(),
        why,
        line: lines.get(name).copied(),
    };
    let mut refused = Vec::new();

    let patterns: Vec<OwnPattern> = said
        .iter()
        .map(|(name, said)| {
            let leads_to = said.address().filter(|address| {
                let is_of_the_web = address_to_look_up(address, "").is_some();

                if !is_of_the_web {
                    refused.push(refusal(name, Why::AddressNotOfTheWeb));
                }

                is_of_the_web
            });

            OwnPattern {
                name: name.to_owned(),
                pattern: said.pattern().to_owned(),
                leads_to: leads_to.map(str::to_owned),
            }
        })
        .collect();

    let (patterns, passed_over) = OwnPatterns::of(patterns);

    refused.extend(
        passed_over
            .iter()
            .map(|passed| refusal(&passed.name, Why::Unfit(passed.why))),
    );

    (Arc::new(patterns), refused)
}

#[cfg(test)]
mod tests {
    use vibeterm_config::Settings;

    use super::compiled;

    #[test]
    fn a_label_nothing_can_be_made_of_is_told_of_with_its_line_and_the_settings_load() {
        let text = "[labels]\nbroken = '('\nempty = 'a*'\nlarge = '\\w{100000}'\nfine = 'x+'\n\n\
                    [labels.sly]\npattern = 'y'\naddress = 'file:///{}'\n";
        let settings = Settings::parsed(text).unwrap();

        let (patterns, refused) = compiled(&settings.config.labels, &settings.lines_of_labels);
        let told: Vec<String> = refused.iter().map(ToString::to_string).collect();

        assert!(!patterns.is_empty());
        assert_eq!(
            told,
            [
                "the label `sly` opens nothing: its address is no http or https one with {} in it (line 7)",
                "the label `broken` is passed over: its pattern is not one (line 2)",
                "the label `empty` is passed over: its pattern matches nothing at all (line 3)",
                "the label `large` is passed over: its pattern is too large (line 4)",
            ]
        );
    }

    #[test]
    fn no_more_than_thirty_two_labels_are_looked_for() {
        let text: String = (10..44).map(|place| format!("l{place} = 'x'\n")).collect();
        let settings = Settings::parsed(&format!("[labels]\n{text}")).unwrap();

        let (_, refused) = compiled(&settings.config.labels, &settings.lines_of_labels);

        assert_eq!(refused.len(), 2);
        assert_eq!(
            refused[0].to_string(),
            "the label `l42` is passed over: there are more than 32 (line 34)"
        );
    }
}
