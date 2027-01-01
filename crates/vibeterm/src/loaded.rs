use std::{path::Path, sync::Arc};

use vibeterm_config::{Config, Overrides, Settings};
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

    pub fn under(mut self, path: &Path, options: &Overrides) -> Self {
        if options.is_empty() {
            return self;
        }

        self.config = match Settings::read_under(path, options) {
            Ok(Settings {
                config,
                lines_of_labels,
                ..
            }) => {
                let (labels, refused) = own_labels::compiled(&config.labels, &lines_of_labels);

                for fault in refused.iter().map(ToString::to_string) {
                    if !self.faults.contains(&fault) {
                        self.faults.push(fault);
                    }
                }

                self.labels = labels;
                Some(config)
            }

            Err(error) => {
                let fault = in_a_line(&error);

                if !self.faults.contains(&fault) {
                    self.faults.push(fault);
                }

                None
            }
        };
        self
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

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use vibeterm_config::{Config, Overrides};

    use super::Loaded;

    #[test]
    fn a_label_said_on_the_command_line_is_looked_for_in_that_window() {
        let path = env::temp_dir().join(format!("vibeterm-labelled-{}.toml", process::id()));

        fs::write(&path, "[window]\npadding = 5\n").unwrap();

        let under = |said: &str| Loaded::default().under(&path, &Overrides::said(&[said]).unwrap());

        let fit = under("labels.issue=#\\d+");
        let unfit = under("labels.issue=(");

        fs::remove_file(&path).unwrap();

        assert!(!fit.labels.is_empty() && fit.faults.is_empty());
        assert!(unfit.labels.is_empty());
        assert_eq!(unfit.faults.len(), 1);
    }

    #[test]
    fn a_window_keeps_its_options_over_what_the_file_says_now() {
        let path = env::temp_dir().join(format!("vibeterm-loaded-{}.toml", process::id()));
        let options = Overrides::said(&["window.padding=1"]).unwrap();

        let heard = |text: &str| {
            fs::write(&path, text).unwrap();

            let told = Loaded {
                config: Some(Config::default()),
                ..Loaded::default()
            };

            told.under(&path, &options)
        };

        let changed = heard("[window]\npadding = 5\nblur = true\n");
        let broken = heard("[window\n");

        fs::remove_file(&path).unwrap();

        let config = changed.config.unwrap();

        assert_eq!(config.window.padding, 1);
        assert!(config.window.blur);
        assert_eq!(broken.config, None);
        assert_eq!(broken.faults.len(), 1);
    }
}
