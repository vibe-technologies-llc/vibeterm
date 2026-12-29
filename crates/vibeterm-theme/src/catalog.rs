use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use crate::{Error, Result, Theme};

pub const DEFAULT: &str = "vibe-dark";

const EXTENSION: &str = "toml";
const SHIPPED: [(&str, &str); 18] = [
    (DEFAULT, include_str!("../themes/vibe-dark.toml")),
    ("vibe-light", include_str!("../themes/vibe-light.toml")),
    ("carbonfox", include_str!("../themes/carbonfox.toml")),
    (
        "catppuccin-latte",
        include_str!("../themes/catppuccin-latte.toml"),
    ),
    (
        "catppuccin-mocha",
        include_str!("../themes/catppuccin-mocha.toml"),
    ),
    ("dracula", include_str!("../themes/dracula.toml")),
    (
        "everforest-dark",
        include_str!("../themes/everforest-dark.toml"),
    ),
    ("gruvbox-dark", include_str!("../themes/gruvbox-dark.toml")),
    (
        "gruvbox-light",
        include_str!("../themes/gruvbox-light.toml"),
    ),
    ("kanagawa", include_str!("../themes/kanagawa.toml")),
    ("nord", include_str!("../themes/nord.toml")),
    ("rose-pine", include_str!("../themes/rose-pine.toml")),
    (
        "rose-pine-dawn",
        include_str!("../themes/rose-pine-dawn.toml"),
    ),
    ("ruby-plum", include_str!("../themes/ruby-plum.toml")),
    (
        "ruby-plum-light",
        include_str!("../themes/ruby-plum-light.toml"),
    ),
    (
        "solarized-dark",
        include_str!("../themes/solarized-dark.toml"),
    ),
    (
        "solarized-light",
        include_str!("../themes/solarized-light.toml"),
    ),
    ("tokyo-night", include_str!("../themes/tokyo-night.toml")),
];

#[derive(Debug, Default)]
pub struct Catalog {
    themes: BTreeMap<String, Theme>,
    pub refused: Vec<Error>,
}

impl Catalog {
    pub fn shipped() -> Self {
        let mut catalog = Self::default();

        for (name, text) in SHIPPED {
            catalog.take(name, Path::new(name), text);
        }

        catalog
    }

    pub fn with_those_in(folder: &Path) -> Result<Self> {
        let mut catalog = Self::shipped();

        for path in theme_files(folder)? {
            let Some(name) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };

            match fs::read_to_string(&path) {
                Ok(text) => catalog.take(name, &path, &text),
                Err(source) => catalog.refused.push(Error::Read { path, source }),
            }
        }

        Ok(catalog)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.themes.keys().map(String::as_str)
    }

    pub fn theme(&self, name: &str) -> Result<&Theme> {
        self.themes.get(name).ok_or_else(|| Error::Unknown {
            name: name.to_owned(),
        })
    }

    fn take(&mut self, name: &str, path: &Path, text: &str) {
        match toml::from_str(text) {
            Ok(theme) => {
                self.themes.insert(name.to_owned(), theme);
            }

            Err(source) => self.refused.push(Error::NotATheme {
                path: path.to_path_buf(),
                source: Box::new(source),
            }),
        }
    }
}

fn theme_files(folder: &Path) -> Result<Vec<PathBuf>> {
    let read_error = |source| Error::Read {
        path: folder.to_path_buf(),
        source,
    };

    let entries = match fs::read_dir(folder) {
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries.map_err(read_error)?,
    };

    let mut files = Vec::new();

    for entry in entries {
        let path = entry.map_err(read_error)?.path();

        if path
            .extension()
            .is_some_and(|extension| extension == EXTENSION)
        {
            files.push(path);
        }
    }

    files.sort();
    Ok(files)
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::Path, process};

    use super::{Catalog, DEFAULT, SHIPPED};
    use crate::{Appearance, Error};

    #[test]
    fn every_theme_shipped_is_read() {
        let catalog = Catalog::shipped();

        assert!(catalog.refused.is_empty(), "{:?}", catalog.refused);
        assert_eq!(catalog.names().count(), SHIPPED.len());
        assert_eq!(catalog.theme(DEFAULT).unwrap().appearance, Appearance::Dark);
    }

    #[test]
    fn an_index_goes_through_the_named_colours_first() {
        let catalog = Catalog::shipped();
        let theme = catalog.theme(DEFAULT).unwrap();

        assert_eq!(theme.indexed(1), theme.normal[1]);
        assert_eq!(theme.indexed(9), theme.bright[1]);
        assert_eq!(theme.indexed(231).to_string(), "#ffffff");
    }

    #[test]
    fn a_person_s_theme_stands_in_for_one_shipped_and_a_broken_one_is_told_of() {
        let folder = env::temp_dir().join(format!("vibeterm-themes-{}", process::id()));
        let light = SHIPPED[1].1;

        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("vibe-dark.toml"), light).unwrap();
        fs::write(folder.join("broken.toml"), "background = 3\n").unwrap();
        fs::write(folder.join("notes.txt"), "not a theme").unwrap();

        let catalog = Catalog::with_those_in(&folder).unwrap();

        fs::remove_dir_all(&folder).unwrap();

        assert_eq!(
            catalog.theme(DEFAULT).unwrap().appearance,
            Appearance::Light
        );
        assert!(matches!(
            catalog.refused.as_slice(),
            [Error::NotATheme { path, .. }] if path.ends_with("broken.toml")
        ));
        assert!(matches!(
            catalog.theme("broken"),
            Err(Error::Unknown { name }) if name == "broken"
        ));
    }

    #[test]
    fn a_themes_folder_never_made_leaves_the_themes_shipped() {
        let catalog = Catalog::with_those_in(Path::new("/nowhere/vibeterm/themes")).unwrap();

        assert_eq!(catalog.names().count(), SHIPPED.len());
    }
}
