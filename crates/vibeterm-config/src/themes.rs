use serde::{Deserialize, Serialize};

pub const DARK_UNLESS_SAID: &str = "vibe-dark";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Themes {
    One(String),
    ByTheDesktop { dark: String, light: String },
}

impl Default for Themes {
    fn default() -> Self {
        Self::One(DARK_UNLESS_SAID.to_owned())
    }
}

impl Themes {
    pub fn named(&self, is_dark: bool) -> &str {
        match self {
            Self::One(name) => name,

            Self::ByTheDesktop { dark, light } => {
                if is_dark {
                    dark
                } else {
                    light
                }
            }
        }
    }

    pub fn follows_the_desktop(&self) -> bool {
        matches!(self, Self::ByTheDesktop { .. })
    }
}
