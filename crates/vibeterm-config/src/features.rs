use std::fmt::Write;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const LONGEST_TAG: usize = 4;

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "Listed", into = "String")]
pub struct Features(Vec<([u8; LONGEST_TAG], u16)>);

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(from = "Listed", into = "String")]
pub struct Families(Vec<String>);

#[derive(Deserialize)]
#[serde(untagged)]
enum Listed {
    InALine(String),
    OneByOne(Vec<String>),
}

impl Features {
    pub fn as_slice(&self) -> &[([u8; LONGEST_TAG], u16)] {
        &self.0
    }
}

impl Families {
    pub fn as_slice(&self) -> &[String] {
        &self.0
    }
}

impl Listed {
    fn parts(self, parts: &[char]) -> Vec<String> {
        let line = match self {
            Self::InALine(line) => line,
            Self::OneByOne(listed) => listed.join(","),
        };

        line.split(parts)
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect()
    }
}

fn feature(said: &str) -> Option<([u8; LONGEST_TAG], u16)> {
    let (tag, value) = match said.split_once('=') {
        Some((tag, value)) => (tag, value.parse().ok()?),

        None => match said.strip_prefix('-') {
            Some(tag) => (tag, 0),
            None => (said.strip_prefix('+').unwrap_or(said), 1),
        },
    };
    let tag: [u8; LONGEST_TAG] = tag.as_bytes().try_into().ok()?;

    tag.iter()
        .all(u8::is_ascii_alphanumeric)
        .then_some((tag, value))
}

impl TryFrom<Listed> for Features {
    type Error = Error;

    fn try_from(listed: Listed) -> Result<Self> {
        listed
            .parts(&[',', ' '])
            .into_iter()
            .map(|said| feature(&said).ok_or(Error::NotAFeature { text: said }))
            .collect::<Result<Vec<_>>>()
            .map(Self)
    }
}

impl From<Listed> for Families {
    fn from(listed: Listed) -> Self {
        Self(listed.parts(&[',']))
    }
}

impl From<Features> for String {
    fn from(features: Features) -> Self {
        let mut line = Self::new();

        for (tag, value) in features.0 {
            if !line.is_empty() {
                line.push_str(", ");
            }

            let tag = Self::from_utf8_lossy(&tag);

            let _ = match value {
                0 => write!(line, "-{tag}"),
                1 => write!(line, "{tag}"),
                value => write!(line, "{tag}={value}"),
            };
        }

        line
    }
}

impl From<Families> for String {
    fn from(families: Families) -> Self {
        families.0.join(", ")
    }
}
