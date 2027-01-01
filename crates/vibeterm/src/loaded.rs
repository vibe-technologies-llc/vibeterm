use std::sync::Arc;

use vibeterm_config::{Config, Settings};
use vibeterm_theme::{Catalog, Theme};
use vibeterm_vt::OwnPatterns;

use crate::{error::Result, own_labels, places::Places};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loaded {
    pub config: Option<Config>,
    pub themes: Vec<(String, Theme)>,
    pub faults: Vec<String>,
    pub labels: Arc<OwnPatterns>,
}

impl Loaded {
    pub fn from(places: &Places) -> Self {
        let mut faults = Vec::new();
        let mut labels = Arc::default();

        let config = match Settings::read(&places.config) {
            Ok(Settings {
                config,
                strangers,
                lines_of_labels,
            }) => {
                let (patterns, refused) = own_labels::compiled(&config.labels, &lines_of_labels);

                faults.extend(strangers.iter().map(ToString::to_string));
                faults.extend(refused.iter().map(ToString::to_string));
                labels = patterns;
                Some(config)
            }

            Err(error) => {
                faults.push(in_a_line(&error));
                None
            }
        };
        let catalog = match Catalog::with_those_in(&places.themes) {
            Ok(catalog) => catalog,

            Err(error) => {
                faults.push(in_a_line(&error));
                Catalog::shipped()
            }
        };

        faults.extend(catalog.refused.iter().map(|error| in_a_line(error)));

        Self {
            config,
            themes: all_of(&catalog).unwrap_or_default(),
            faults,
            labels,
        }
    }
}

fn all_of(catalog: &Catalog) -> Result<Vec<(String, Theme)>> {
    catalog
        .names()
        .map(|name| Ok((name.to_owned(), catalog.theme(name)?.clone())))
        .collect()
}

pub fn in_a_line(error: &dyn std::error::Error) -> String {
    let mut line = error.to_string();
    let mut cause = error.source();

    while let Some(below) = cause {
        let below_it = below.to_string();
        let first = below_it.lines().next().unwrap_or_default();

        line.push_str(": ");
        line.push_str(first);
        cause = below.source();
    }

    line
}
