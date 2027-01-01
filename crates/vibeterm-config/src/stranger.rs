use std::{collections::BTreeMap, fmt};

use toml_edit::{Document, Item};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stranger {
    pub key: String,
    pub line: Option<usize>,
}

impl fmt::Display for Stranger {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "`{}` is no setting", self.key)?;

        match self.line {
            Some(line) => write!(formatter, " (line {line})"),
            None => Ok(()),
        }
    }
}

impl Stranger {
    pub(crate) fn found(text: &str, keys: Vec<String>) -> Vec<Self> {
        if keys.is_empty() {
            return Vec::new();
        }

        let document = Document::parse(text).ok();

        keys.into_iter()
            .map(|key| Self {
                line: document
                    .as_ref()
                    .and_then(|document| start_of(document.as_item(), &key))
                    .map(|start| line_at(text, start)),
                key,
            })
            .collect()
    }
}

pub(crate) fn lines_of_entries<'a>(
    text: &str,
    table: &str,
    names: impl Iterator<Item = &'a str>,
) -> BTreeMap<String, usize> {
    let mut names = names.peekable();

    if names.peek().is_none() {
        return BTreeMap::new();
    }

    let Ok(document) = Document::parse(text) else {
        return BTreeMap::new();
    };
    let Some(entries) = document.get(table).and_then(Item::as_table_like) else {
        return BTreeMap::new();
    };

    names
        .filter_map(|name| {
            let (key, item) = entries.get_key_value(name)?;

            let start = key.span().or_else(|| item.span())?.start;

            Some((name.to_owned(), line_at(text, start)))
        })
        .collect()
}

fn line_at(text: &str, start: usize) -> usize {
    text[..start].matches('\n').count() + 1
}

fn start_of(item: &Item, key: &str) -> Option<usize> {
    let mut item = item;
    let mut start = None;

    for part in key.split('.') {
        let (named, within) = item.as_table_like()?.get_key_value(part)?;

        start = named.span().map(|span| span.start);
        item = within;
    }

    start
}
