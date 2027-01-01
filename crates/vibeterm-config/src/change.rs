use std::{
    fs, io,
    path::{Path, PathBuf},
    process,
};

use toml_edit::{Array, DocumentMut, InlineTable, Item, Table, Value};

use crate::{Error, Result, Settings, Strokes};

#[derive(Clone, Debug, PartialEq)]
pub enum Said {
    Yes(bool),
    Number(i64),
    Fraction(f64),
    Text(String),
    Several(Vec<String>),
    Themes { dark: String, light: String },
    AsMade,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub key: String,
    pub said: Said,
}

impl Change {
    pub fn of(key: &str, said: Said) -> Self {
        Self {
            key: key.to_owned(),
            said,
        }
    }

    pub fn removing_an_entry(table: &str, name: &str) -> Self {
        Self::of(&format!("{table}.\"{name}\""), Said::AsMade)
    }

    pub fn of_a_host(host: &str, key: &str, said: Said) -> Self {
        Self {
            key: format!("hosts.\"{host}\".{key}"),
            said,
        }
    }

    fn parts(&self) -> Vec<&str> {
        let mut parts = Vec::new();
        let mut left = self.key.as_str();

        while !left.is_empty() {
            let quoted = left
                .strip_prefix('"')
                .and_then(|rest| rest.rsplit_once('"'))
                .map(|(part, rest)| (part, rest.strip_prefix('.').unwrap_or(rest)));
            let (part, rest) = quoted
                .or_else(|| left.split_once('.'))
                .unwrap_or((left, ""));

            parts.push(part);
            left = rest;
        }

        parts
    }

    pub fn made_to(&self, text: &str) -> Result<String> {
        let mut document = text
            .parse::<DocumentMut>()
            .map_err(|source| Error::NotEditable {
                source: Box::new(source),
            })?;

        let mut tables = self.parts();

        let is_of_what_is_sent = matches!(tables[..], ["send", _]);

        let key = tables.pop().unwrap_or_default();
        let is_dropped = self.said == Said::AsMade;
        let mut table = document.as_table_mut() as &mut dyn toml_edit::TableLike;

        for name in tables {
            if table.get(name).is_none() {
                if is_dropped {
                    return Ok(document.to_string());
                }

                let mut made = Table::new();

                made.set_implicit(true);
                table.insert(name, Item::Table(made));
            }

            table = table
                .get_mut(name)
                .and_then(Item::as_table_like_mut)
                .ok_or_else(|| Error::NotATable {
                    key: name.to_owned(),
                })?;
        }

        let mut value: Value = match &self.said {
            Said::Yes(yes) => Value::from(*yes),
            Said::Number(number) => Value::from(*number),
            Said::Fraction(fraction) => Value::from(*fraction),
            Said::Text(text) => Value::from(text.as_str()),
            Said::Several(texts) => Value::from(texts.iter().collect::<Array>()),

            Said::Themes { dark, light } => {
                let pair = [("dark", dark.as_str()), ("light", light.as_str())];

                Value::from(pair.into_iter().collect::<InlineTable>())
            }

            Said::AsMade => {
                table.remove(key);

                if is_of_what_is_sent {
                    remove_every_spelling(table, key);
                }

                return Ok(document.to_string());
            }
        };

        match table.get_mut(key) {
            Some(Item::Value(before)) => {
                *value.decor_mut() = before.decor().clone();
                *before = value;
            }

            Some(item) => *item = Item::Value(value),

            None => {
                table.insert(key, Item::Value(value));
            }
        }

        Ok(document.to_string())
    }

    pub fn written_to(&self, path: &Path) -> Result<()> {
        let real = behind_links(path);
        let write_error = |source| Error::Write {
            path: real.clone(),
            source,
        };

        let before = match fs::read_to_string(&real) {
            Ok(text) => text,
            Err(source) if source.kind() == io::ErrorKind::NotFound => String::new(),
            Err(source) => return Err(Error::Read { path: real, source }),
        };
        let after = self.made_to(&before)?;

        Settings::parsed(&after)?;

        if let Some(folder) = real.parent() {
            fs::create_dir_all(folder).map_err(write_error)?;
        }

        let beside = real.with_extension(format!("{}.new", process::id()));

        fs::write(&beside, after)
            .and_then(|()| match fs::metadata(&real) {
                Ok(said) => fs::set_permissions(&beside, said.permissions()),
                Err(_) => Ok(()),
            })
            .and_then(|()| fs::rename(&beside, &real))
            .map_err(|source| {
                let _ = fs::remove_file(&beside);

                write_error(source)
            })
    }
}

fn remove_every_spelling(table: &mut dyn toml_edit::TableLike, chord: &str) {
    let Ok(wanted) = chord.parse::<Strokes>() else {
        return;
    };
    let spellings: Vec<String> = table
        .iter()
        .map(|(spelled, _)| spelled.to_owned())
        .filter(|spelled| {
            spelled
                .parse::<Strokes>()
                .is_ok_and(|strokes| strokes == wanted)
        })
        .collect();

    for spelled in spellings {
        table.remove(&spelled);
    }
}

fn behind_links(path: &Path) -> PathBuf {
    const MOST_LINKS: usize = 40;

    let mut real = path.to_path_buf();

    for _ in 0..MOST_LINKS {
        match fs::read_link(&real) {
            Ok(target) => real = real.parent().unwrap_or(Path::new("/")).join(target),
            Err(_) => break,
        }
    }

    real
}

#[cfg(test)]
mod tests {
    use std::{env, fs, os::unix::fs::symlink, process};

    use super::{Change, Said};
    use crate::Settings;

    const WRITTEN: &str = "\
# mine
theme = \"mine\" # the good one

[font]
size = 14 # large
odd = 1

[keys]
copy = \"ctrl+c\"
";

    fn changed(text: &str, key: &str, said: Said) -> String {
        Change::of(key, said).made_to(text).unwrap()
    }

    #[test]
    fn a_change_leaves_the_comments_the_order_and_what_nobody_knows() {
        assert_eq!(
            changed(WRITTEN, "font.size", Said::Fraction(12.5)),
            WRITTEN.replace("size = 14 ", "size = 12.5 ")
        );
        assert_eq!(
            changed(WRITTEN, "theme", Said::AsMade),
            WRITTEN.replace("# mine\ntheme = \"mine\" # the good one\n", "")
        );
        assert_eq!(changed(WRITTEN, "font.family", Said::AsMade), WRITTEN);
    }

    #[test]
    fn a_change_to_a_file_never_written_makes_the_table_it_needs() {
        let text = changed("", "cursor.blink", Said::Yes(true));

        assert_eq!(text, "[cursor]\nblink = true\n");
        assert!(Settings::parsed(&text).unwrap().config.cursor.blink);
        assert_eq!(changed("", "cursor.blink", Said::AsMade), "");
        assert!(
            Change::of("theme.dark", Said::Text("x".to_owned()))
                .made_to("theme = \"one\"\n")
                .is_err()
        );
    }

    #[test]
    fn a_rule_for_a_host_with_dots_in_its_name_is_one_table() {
        let change = Change::of_a_host("db.lan", "production", Said::Yes(true));
        let text = change.made_to("").unwrap();
        let hosts = Settings::parsed(&text).unwrap().config.hosts;

        assert!(hosts.rule_for("db.lan").is_production());
        assert!(!hosts.rule_for("db").is_production());
    }

    #[test]
    fn an_entry_is_removed_however_it_is_spelled_and_the_comments_stay() {
        let text = "# mine\n[send]\n\"Shift+Ctrl+.\" = \"a\" # dot\n\"alt+x\" = \"b\" # keep\n\n\
                    [hosts.\"prod-\\\"*\"]\nproduction = true\n\n# the box\n[hosts.box]\ncolour = \"red\"\n";
        let chord = "ctrl+shift+.".parse::<crate::Chord>().unwrap();

        let unsent = Change::removing_an_entry("send", &chord.to_string())
            .made_to(text)
            .unwrap();
        let unruled = Change::removing_an_entry("hosts", "prod-\"*")
            .made_to(&unsent)
            .unwrap();
        let settings = Settings::parsed(&unruled).unwrap().config;

        assert_eq!(settings.send.iter().count(), 1);
        assert_eq!(
            settings
                .hosts
                .iter()
                .map(|(name, _)| name)
                .collect::<Vec<_>>(),
            ["box"]
        );
        assert!(unruled.starts_with("# mine\n[send]\n\"alt+x\" = \"b\" # keep\n"));
        assert!(unruled.contains("# the box\n[hosts.box]"));
    }

    #[test]
    fn a_light_and_a_dark_theme_are_written_together() {
        let said = Said::Themes {
            dark: "night".to_owned(),
            light: "day".to_owned(),
        };
        let text = changed("theme = \"one\"\n", "theme", said);

        assert_eq!(text, "theme = { dark = \"night\", light = \"day\" }\n");
        assert!(
            Settings::parsed(&text)
                .unwrap()
                .config
                .theme
                .follows_the_desktop()
        );
    }

    #[test]
    fn a_settings_file_that_is_a_link_stays_one() {
        let folder = env::temp_dir().join(format!("vibeterm-change-{}", process::id()));
        let real = folder.join("dotfiles.toml");
        let link = folder.join("config.toml");

        fs::create_dir_all(&folder).unwrap();
        fs::write(&real, WRITTEN).unwrap();
        symlink(&real, &link).unwrap();

        Change::of("window.padding", Said::Number(3))
            .written_to(&link)
            .unwrap();

        let is_a_link = link.symlink_metadata().unwrap().is_symlink();
        let written = fs::read_to_string(&real).unwrap();

        fs::remove_dir_all(&folder).unwrap();

        assert!(is_a_link);
        assert_eq!(Settings::parsed(&written).unwrap().config.window.padding, 3);
    }

    #[test]
    fn a_link_to_a_file_not_yet_made_makes_that_file() {
        let folder = env::temp_dir().join(format!("vibeterm-dangling-{}", process::id()));
        let link = folder.join("config.toml");

        fs::create_dir_all(&folder).unwrap();
        symlink("dotfiles.toml", &link).unwrap();

        Change::of("window.padding", Said::Number(3))
            .written_to(&link)
            .unwrap();

        let is_a_link = link.symlink_metadata().unwrap().is_symlink();
        let is_made = folder.join("dotfiles.toml").is_file();

        fs::remove_dir_all(&folder).unwrap();

        assert!(is_a_link && is_made);
    }

    #[test]
    fn a_change_that_could_not_be_read_back_leaves_the_file_as_it_was() {
        let path = env::temp_dir().join(format!("vibeterm-refused-{}.toml", process::id()));
        let wrong = Change::of("font.features", Said::Text("liga=off".to_owned()));
        let right = Change::of("window.padding", Said::Number(3));

        for (text, change) in [(WRITTEN, wrong), ("version = 9\n", right)] {
            fs::write(&path, text).unwrap();

            assert!(change.written_to(&path).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }

        fs::remove_file(&path).unwrap();
    }
}
