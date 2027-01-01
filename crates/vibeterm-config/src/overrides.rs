use std::{iter, path::Path};

use toml::{Table, Value};
use toml_edit::Key;

use crate::{Error, Result, Settings, Stranger, Strokes, config::text_of};

const OF_THE_PROCESS: [&str; 4] = [
    "version",
    "window.restore",
    "window.gpu",
    "terminal.obeys-programs-inside",
];
const SENT: &str = "send";

#[derive(Clone, Debug, PartialEq)]
struct Override {
    written: String,
    path: Vec<String>,
    value: Value,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overrides(Vec<Override>);

impl Overrides {
    pub fn said(written: &[impl AsRef<str>]) -> Result<Self> {
        written
            .iter()
            .map(|written| Override::said(written.as_ref()))
            .collect::<Result<_>>()
            .map(Self)
    }

    pub fn written(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|said| said.written.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn holds(&self) -> Vec<String> {
        self.0.iter().flat_map(Override::leaves).collect()
    }

    pub fn of_one_window(&self) -> Result<()> {
        let of_the_process = self.holds().into_iter().find(|held| {
            OF_THE_PROCESS
                .iter()
                .any(|key| held == key || is_within(held, key))
        });

        match of_the_process {
            Some(key) => Err(Error::OfTheProcess { key }),
            None => Ok(()),
        }
    }

    pub fn check(&self, path: &Path) -> Result<()> {
        if self.is_empty() {
            return Ok(());
        }

        let text = Some(text_of(path))
            .and_then(Result::ok)
            .filter(|text| Settings::parsed(text).is_ok())
            .unwrap_or_default();

        let laid =
            Settings::parsed_under(&text, self).map_err(|source| self.blamed(&text, source))?;

        match self.unknown_among(&laid.strangers) {
            Some(key) => Err(Error::NoSuchSetting { key }),
            None => Ok(()),
        }
    }

    pub(crate) fn lay_over(&self, settings: &mut Table) -> Result<()> {
        self.0
            .iter()
            .try_for_each(|said| lay(settings, &said.path, &said.value))
    }

    fn unknown_among(&self, strangers: &[Stranger]) -> Option<String> {
        let held = self.holds();

        strangers
            .iter()
            .map(|stranger| &stranger.key)
            .find(|unknown| {
                held.iter().any(|held| {
                    held == *unknown || is_within(held, unknown) || is_within(unknown, held)
                })
            })
            .cloned()
    }

    fn blamed(&self, text: &str, source: Error) -> Error {
        let refused_by_itself = self.0.iter().find_map(|said| {
            let alone = Self(vec![said.clone()]);
            let refusal = Settings::parsed_under(text, &alone).err()?;

            Some((said, refusal))
        });
        let (option, source) = match (refused_by_itself, self.0.first()) {
            (Some((said, refusal)), _) => (said, refusal),
            (None, Some(first)) => (first, source),
            (None, None) => return source,
        };

        Error::OptionNotTaken {
            option: option.written.clone(),
            source: Box::new(source),
        }
    }
}

impl Override {
    fn said(written: &str) -> Result<Self> {
        let (path, value) = written
            .match_indices('=')
            .find_map(|(at, _)| {
                let keys = Key::parse(written[..at].trim()).ok()?;

                Some((keys, &written[at + 1..]))
            })
            .ok_or_else(|| Error::NotAnOption {
                text: written.to_owned(),
            })?;

        Ok(Self {
            written: written.to_owned(),
            path: path.iter().map(|key| key.get().to_owned()).collect(),
            value: read_as_toml_or_as_text(value),
        })
    }

    fn leaves(&self) -> Vec<String> {
        leaves_of(self.path.join("."), &self.value)
    }
}

fn leaves_of(key: String, value: &Value) -> Vec<String> {
    match value {
        Value::Table(table) => table
            .iter()
            .flat_map(|(name, value)| leaves_of(format!("{key}.{name}"), value))
            .collect(),

        _ => iter::once(key).collect(),
    }
}

fn is_within(key: &str, table: &str) -> bool {
    key.strip_prefix(table)
        .is_some_and(|rest| rest.starts_with('.'))
}

fn read_as_toml_or_as_text(value: &str) -> Value {
    const KEY: &str = "value";

    let read = format!("{KEY} = {value}")
        .parse::<Table>()
        .ok()
        .filter(|table| table.len() == 1)
        .and_then(|mut table| table.remove(KEY));

    read.unwrap_or_else(|| Value::String(value.to_owned()))
}

fn lay(table: &mut Table, path: &[String], value: &Value) -> Result<()> {
    match path {
        [] => {}
        [name] => merge(table, name, value),

        [name, rest @ ..] => {
            let within = table
                .entry(name.clone())
                .or_insert_with(|| Value::Table(Table::new()))
                .as_table_mut()
                .ok_or_else(|| Error::NotATable { key: name.clone() })?;

            if name == SENT
                && let [chord] = rest
            {
                remove_other_spellings(within, chord);
            }

            lay(within, rest, value)?;
        }
    }

    Ok(())
}

fn merge(table: &mut Table, name: &str, value: &Value) {
    match (table.get_mut(name), value) {
        (Some(Value::Table(before)), Value::Table(after)) => {
            for (name, value) in after {
                merge(before, name, value);
            }
        }

        _ => {
            table.insert(name.to_owned(), value.clone());
        }
    }
}

fn remove_other_spellings(sent: &mut Table, chord: &str) {
    let Ok(wanted) = chord.parse::<Strokes>() else {
        return;
    };

    sent.retain(|spelled, _| {
        spelled
            .parse::<Strokes>()
            .map_or(true, |strokes| strokes != wanted)
    });
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::Path, process};

    use vibeterm_core::{Key, KeyEvent, Modifiers};

    use super::Overrides;
    use crate::{Action, Config, CursorShape, Error, Settings, Start};

    fn said(written: &[&str]) -> Overrides {
        Overrides::said(written).unwrap()
    }

    fn laid(text: &str, written: &[&str]) -> Config {
        Settings::parsed_under(text, &said(written)).unwrap().config
    }

    #[test]
    fn a_value_is_read_as_toml_and_else_as_the_text_it_is() {
        let config = laid(
            "",
            &[
                "theme=nord",
                "font.size=14",
                "cursor.shape=\"beam\"",
                "cursor.blink=true",
                "font.fallback=[\"A B\", \"C\"]",
                "window.padding=3",
                "window.start=full-screen",
                "terminal.web-search=https://example.org/?q={}",
                "terminal.word-breaks=",
            ],
        );

        assert_eq!(config.theme.named(true), "nord");
        assert_eq!(config.font.size.points(), 14.0);
        assert_eq!(config.cursor.shape, CursorShape::Beam);
        assert!(config.cursor.blink);
        assert_eq!(config.font.fallback.as_slice(), ["A B", "C"]);
        assert_eq!(config.window.padding, 3);
        assert_eq!(config.window.start, Start::FullScreen);
        assert_eq!(config.terminal.web_search, "https://example.org/?q={}");
        assert_eq!(config.terminal.word_breaks, "");
    }

    #[test]
    fn a_key_may_be_quoted_and_hold_dots_and_signs_of_its_own() {
        let config = laid(
            "",
            &["hosts.\"db.lan\".production=true", "send.\"ctrl+=\"=x=y"],
        );
        let struck = KeyEvent::pressed(Key::Letter('='), Modifiers::CONTROL);

        assert!(config.hosts.rule_for("db.lan").is_production());
        assert_eq!(config.send.by(&struck, None), Some("x=y"));
    }

    #[test]
    fn what_is_laid_over_wins_and_leaves_the_rest_of_its_table() {
        let file = "[font]\nsize = 20\nligatures = true\n[keys]\ncopy = \"f1\"\n\
                    [send]\n\"Shift+Ctrl+x\" = \"file\"\n";
        let config = laid(
            file,
            &[
                "font={size=12}",
                "keys.copy=f2",
                "send.\"ctrl+shift+x\"=said",
            ],
        );

        assert_eq!(config.font.size.points(), 12.0);
        assert!(config.font.ligatures);
        assert_eq!(
            config.keys.of(Action::Copy),
            laid("[keys]\ncopy = \"f2\"", &[]).keys.of(Action::Copy)
        );
        assert_eq!(
            config.send.iter().map(|(_, text)| text).collect::<Vec<_>>(),
            ["said"]
        );
    }

    #[test]
    fn what_has_no_key_and_value_is_no_option() {
        for wrong in ["theme", "=nord", "font..size=1", "send.\"ctrl=x"] {
            assert!(
                matches!(
                    Overrides::said(&[wrong]),
                    Err(Error::NotAnOption { text }) if text == wrong
                ),
                "{wrong}"
            );
        }
    }

    #[test]
    fn an_unknown_key_or_a_value_not_taken_is_refused_by_name() {
        let nowhere = Path::new("/nowhere/vibeterm/config.toml");

        for (written, unknown) in [
            ("font.colour=red", "font.colour"),
            ("nothing.at=all", "nothing"),
            ("keys.fly=f1", "keys.fly"),
        ] {
            assert!(
                matches!(
                    said(&[written]).check(nowhere),
                    Err(Error::NoSuchSetting { key }) if key == unknown
                ),
                "{written}"
            );
        }

        for written in [
            "font.size=huge",
            "window.start=minimized",
            "theme.dark=nord",
            "font.size.points=1",
            "keys.copy=nonsense",
        ] {
            assert!(
                matches!(
                    said(&["theme=nord", written]).check(nowhere),
                    Err(Error::OptionNotTaken { option, .. }) if option == written
                ),
                "{written}"
            );
        }

        assert!(said(&["theme=nord", "font.size=9"]).check(nowhere).is_ok());
    }

    #[test]
    fn what_belongs_to_the_process_is_not_for_one_window() {
        for (written, key) in [
            ("window.restore=true", "window.restore"),
            ("window={gpu=\"x\"}", "window.gpu"),
            (
                "terminal.obeys-programs-inside=true",
                "terminal.obeys-programs-inside",
            ),
            ("version=1", "version"),
        ] {
            assert!(
                matches!(
                    said(&[written]).of_one_window(),
                    Err(Error::OfTheProcess { key: named }) if named == key
                ),
                "{written}"
            );
        }

        assert!(said(&["window.padding=1"]).of_one_window().is_ok());
    }

    #[test]
    fn the_options_are_laid_over_again_once_the_file_has_changed() {
        let path = env::temp_dir().join(format!("vibeterm-overrides-{}.toml", process::id()));
        let overrides = said(&["font.size=9"]);

        let read = || Settings::read_under(&path, &overrides).unwrap().config;

        fs::write(&path, "[font]\nsize = 20\n").unwrap();

        let before = read();

        fs::write(&path, "[font]\nsize = 21\nligatures = true\n").unwrap();

        let after = read();
        let written = fs::read_to_string(&path).unwrap();

        fs::remove_file(&path).unwrap();

        assert_eq!(before.font.size.points(), 9.0);
        assert_eq!(after.font.size.points(), 9.0);
        assert!(after.font.ligatures && !before.font.ligatures);
        assert!(written.contains("size = 21"));
    }
}
