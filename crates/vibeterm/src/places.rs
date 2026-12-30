use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use crate::error::{Error, Result};

const FOLDER: &str = "vibeterm";
const CONFIG: &str = "config.toml";
const THEMES: &str = "themes";
const LAYOUTS: &str = "layouts";
const FONTS: &str = "fonts";
const SHELLS: &str = "shells";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    pub config: PathBuf,
    pub themes: PathBuf,
    pub layouts: PathBuf,
    pub fonts: Option<PathBuf>,
    pub shells: Option<PathBuf>,
    pub state: Option<PathBuf>,
}

impl Places {
    pub fn found(config: Option<&Path>) -> Result<Self> {
        let home = env::var_os("HOME");
        let found = Self::under(config, env::var_os("XDG_CONFIG_HOME"), home.clone())?;

        let kept = kept_under(env::var_os("XDG_CACHE_HOME"), home.clone(), ".cache");
        let state = kept_under(env::var_os("XDG_STATE_HOME"), home, ".local/state");

        Ok(Self {
            fonts: kept.as_ref().map(|folder| folder.join(FONTS)),
            shells: kept.map(|folder| folder.join(SHELLS)),
            state,
            ..found
        })
    }

    fn under(
        config: Option<&Path>,
        config_home: Option<OsString>,
        home: Option<OsString>,
    ) -> Result<Self> {
        let folder = kept_under(config_home, home, ".config").ok_or(Error::NoHome)?;

        Ok(Self {
            config: config.map_or_else(|| folder.join(CONFIG), Path::to_path_buf),
            themes: folder.join(THEMES),
            layouts: folder.join(LAYOUTS),
            fonts: None,
            shells: None,
            state: None,
        })
    }
}

fn kept_under(
    said: Option<OsString>,
    home: Option<OsString>,
    unless_said: &str,
) -> Option<PathBuf> {
    said.map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| {
            home.filter(|home| !home.is_empty())
                .map(|home| PathBuf::from(home).join(unless_said))
        })
        .map(|folder| folder.join(FOLDER))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::Places;
    use crate::error::Error;

    #[test]
    fn settings_are_where_the_desktop_says_and_under_home_otherwise() {
        let said = Places::under(None, Some("/set".into()), Some("/home/me".into())).unwrap();
        let relative = Places::under(None, Some("set".into()), Some("/home/me".into())).unwrap();

        assert_eq!(said.config, PathBuf::from("/set/vibeterm/config.toml"));
        assert_eq!(
            relative.themes,
            PathBuf::from("/home/me/.config/vibeterm/themes")
        );
        assert!(matches!(
            Places::under(None, None, None),
            Err(Error::NoHome)
        ));
    }

    #[test]
    fn a_file_named_on_the_command_line_stands_in_for_the_settings_alone() {
        let places = Places::under(Some(Path::new("other.toml")), Some("/set".into()), None);

        assert_eq!(
            places.unwrap(),
            Places {
                config: PathBuf::from("other.toml"),
                themes: PathBuf::from("/set/vibeterm/themes"),
                layouts: PathBuf::from("/set/vibeterm/layouts"),
                fonts: None,
                shells: None,
                state: None,
            }
        );
    }
}
