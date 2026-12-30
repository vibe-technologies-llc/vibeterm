use std::{
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process,
};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::record::{self, SavedTab};

const VERSION: u32 = 1;
const ENDING: &str = "toml";
const MOST_LAYOUTS: usize = 100;
const MOST_BYTES: u64 = 64 * 1024;
const LONGEST_NAME: usize = 60;

pub type Result<T> = std::result::Result<T, Fault>;

#[derive(Debug, Error)]
pub enum Fault {
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("the layout is larger than {MOST_BYTES} bytes")]
    TooLarge,
    #[error("the layout could not be parsed")]
    Parse(#[from] Box<toml::de::Error>),
    #[error("the layout is of version {version}, which this vibeterm does not know")]
    UnknownVersion { version: u32 },
    #[error("the layout does not fit together")]
    Unfit(#[from] record::Fault),
    #[error("the layout could not be written out")]
    Format(#[from] toml::ser::Error),
    #[error("could not write {}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

#[derive(Debug)]
pub struct Layout {
    pub name: String,
    pub tab: Result<SavedTab>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct Written {
    version: u32,
    tab: SavedTab,
}

#[derive(Deserialize)]
struct Header {
    version: u32,
}

impl Layout {
    pub fn all_in(folder: &Path) -> Vec<Self> {
        let Ok(files) = fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut layouts: Vec<Self> = files
            .flatten()
            .map(|file| file.path())
            .filter(|path| {
                path.extension().is_some_and(|ending| ending == ENDING) && path.is_file()
            })
            .filter_map(|path| {
                let name = path.file_stem()?.to_str()?.to_owned();

                (fit_to_name_a_file(&name).as_deref() == Some(&name)).then(|| Self {
                    name,
                    tab: read(&path),
                })
            })
            .take(MOST_LAYOUTS)
            .collect();

        layouts.sort_by(|one, other| one.name.cmp(&other.name));
        layouts
    }
}

pub fn fit_to_name_a_file(typed: &str) -> Option<String> {
    let fit: String = typed
        .trim()
        .chars()
        .map(|letter| {
            if letter.is_alphanumeric() || " -_.+".contains(letter) {
                letter
            } else {
                '-'
            }
        })
        .take(LONGEST_NAME)
        .collect();
    let fit = fit.trim_start_matches('.').trim();

    (!fit.is_empty() && !fit.starts_with('.')).then(|| fit.to_owned())
}

fn read(path: &Path) -> Result<SavedTab> {
    let mut text = String::new();

    File::open(path)
        .and_then(|file| file.take(MOST_BYTES + 1).read_to_string(&mut text))
        .map_err(|source| Fault::Read {
            path: path.to_path_buf(),
            source,
        })?;

    if text.len() as u64 > MOST_BYTES {
        return Err(Fault::TooLarge);
    }

    parsed(&text)
}

fn parsed(text: &str) -> Result<SavedTab> {
    let Header { version } = toml::from_str(text).map_err(Box::new)?;

    if version != VERSION {
        return Err(Fault::UnknownVersion { version });
    }

    let Written { tab, .. } = toml::from_str(text).map_err(Box::new)?;

    tab.check()?;
    Ok(tab)
}

pub fn write(folder: &Path, name: &str, tab: SavedTab) -> Result<PathBuf> {
    let text = toml::to_string(&Written {
        version: VERSION,
        tab,
    })?;
    let path = folder.join(format!("{name}.{ENDING}"));
    let beside = folder.join(format!(".{}.{}.new", name, process::id()));

    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(folder)
        .and_then(|()| {
            OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(&beside)
        })
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&beside, &path))
        .map_err(|source| Fault::Write {
            path: path.clone(),
            source,
        })?;

    Ok(path)
}

#[cfg(test)]
mod tests {
    use std::{env, fs, process};

    use super::{Layout, fit_to_name_a_file, parsed, write};
    use crate::record::{Direction, SavedSplit, SavedTab};

    fn tab() -> SavedTab {
        let one = |command: Option<&str>| {
            Box::new(SavedSplit::One {
                folder: Some("/srv/api".to_owned()),
                command: command.map(str::to_owned),
            })
        };

        SavedTab {
            name: Some("api".to_owned()),
            focused: 1,
            filled: false,
            split: SavedSplit::Two {
                direction: Direction::Across,
                share: 0.6,
                first: one(Some("cargo watch -x \"test\"\necho done")),
                second: one(None),
            },
        }
    }

    #[test]
    fn a_layout_is_read_back_as_it_was_written() {
        let folder = env::temp_dir().join(format!("vibeterm-layouts-{}", process::id()));
        let inside = folder.join("layouts");

        write(&inside, "api", tab()).unwrap();
        fs::write(inside.join("broken.toml"), "version = 1").unwrap();
        fs::write(inside.join("note.txt"), "").unwrap();

        let layouts = Layout::all_in(&inside);

        fs::remove_dir_all(&folder).unwrap();

        assert_eq!(layouts.len(), 2);
        assert_eq!(layouts[0].name, "api");
        assert_eq!(layouts[0].tab.as_ref().unwrap(), &tab());
        assert_eq!(layouts[1].name, "broken");
        assert!(layouts[1].tab.is_err());
    }

    #[test]
    fn a_layout_of_another_version_or_that_does_not_fit_is_refused() {
        for text in [
            "version = 2\n[tab.split]\nkind = \"one\"\n",
            "version = 1\n[tab]\nfocused = 3\n[tab.split]\nkind = \"one\"\n",
            "version = 1\n[tab]\nsurprise = 1\n[tab.split]\nkind = \"one\"\n",
        ] {
            assert!(parsed(text).is_err(), "{text}");
        }

        assert!(parsed("version = 1\n[tab.split]\nkind = \"one\"\n").is_ok());
    }

    #[test]
    fn a_name_never_leaves_the_folder_or_hides_in_it() {
        assert_eq!(fit_to_name_a_file("  my api "), Some("my api".to_owned()));
        assert_eq!(
            fit_to_name_a_file("../../etc/x"),
            Some("-..-etc-x".to_owned())
        );
        assert_eq!(fit_to_name_a_file(" .. "), None);
        assert_eq!(fit_to_name_a_file(""), None);
        assert_eq!(fit_to_name_a_file(". ."), None);
        assert_eq!(fit_to_name_a_file(". .hidden"), None);
    }
}
