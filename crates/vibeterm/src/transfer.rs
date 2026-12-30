use std::{
    env,
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use vibeterm_pty::{Program, is_sandboxed};
use vibeterm_vt::laid_bare;

use crate::{
    opening::on_the_path,
    remote::{Connection, Refusal},
};

const SCP: &str = "scp";
const SFTP: &str = "sftp";
const LONGEST_FILE: u64 = 1 << 16;
const LONGEST_NAME: usize = 120;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Transfer {
    Send {
        files: Vec<PathBuf>,
        to: Option<String>,
    },
    Fetch {
        path: String,
        into: PathBuf,
    },
}

impl Transfer {
    pub fn program(&self, connection: &Connection) -> Result<Program, Refusal> {
        started_by(SCP, self.arguments(connection))
    }

    fn arguments(&self, connection: &Connection) -> Vec<OsString> {
        let mut args: Vec<OsString> = ["-s", "-r"].map(Into::into).to_vec();

        args.extend(connection.options_of_a_transfer());
        args.push("--".into());

        match self {
            Self::Send { files, to } => {
                args.extend(files.iter().map(|file| file.clone().into_os_string()));
                args.push(there(connection, &as_a_folder(to.as_deref())));
            }

            Self::Fetch { path, into } => {
                args.push(there(connection, &taken_as_it_is(from_home(path))));
                args.push(into.clone().into_os_string());
            }
        }

        args
    }

    pub fn title(&self) -> String {
        match self {
            Self::Send { files, .. } => format!("Sending {}", told(files)),
            Self::Fetch { path, .. } => format!("Downloading {}", name_in(path)),
        }
    }

    pub fn done(&self, connection: &Connection) -> String {
        match self {
            Self::Send { files, to } => format!(
                "Sent {} to {connection}:{}",
                told(files),
                laid_bare(to.as_deref().unwrap_or("~"))
            ),

            Self::Fetch { into, .. } => {
                let home = env::home_dir();
                let shown = home
                    .and_then(|home| Some(Path::new("~").join(into.strip_prefix(home).ok()?)))
                    .unwrap_or_else(|| into.clone());

                format!("Saved as {}", laid_bare(&shown.to_string_lossy()))
            }
        }
    }

    pub fn failed(&self, connection: &Connection) -> String {
        match self {
            Self::Send { .. } => format!("Not everything was sent to {connection}."),

            Self::Fetch { path, .. } => {
                format!("{} was not downloaded from {connection}.", name_in(path))
            }
        }
    }
}

pub fn by_sftp(connection: &Connection, folder: Option<&str>) -> Result<Program, Refusal> {
    started_by(SFTP, arguments_of_sftp(connection, folder))
}

fn arguments_of_sftp(connection: &Connection, folder: Option<&str>) -> Vec<OsString> {
    let mut args: Vec<OsString> = connection.options_of_a_transfer();

    args.push("--".into());
    args.push(there(connection, from_home(folder.unwrap_or_default())));
    args
}

pub fn told(files: &[PathBuf]) -> String {
    match files {
        [file] => name_in(&file.to_string_lossy()),
        files => format!("{} files", files.len()),
    }
}

pub fn name_in(path: &str) -> String {
    laid_bare(last_part(path))
}

fn last_part(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
}

pub fn joined(folder: Option<&str>, path: &str) -> String {
    if path.starts_with(['/', '~']) {
        return path.to_owned();
    }

    let path = path.trim_start_matches("./");

    match folder {
        Some(folder) => format!("{}/{path}", folder.trim_end_matches('/')),
        None => path.to_owned(),
    }
}

pub fn folder_in_a_title<'a>(title: &'a str, this_host: &str) -> Option<&'a str> {
    let (who, path) = title.trim().split_once(':')?;
    let path = path.trim();

    let (_, host) = who.split_once('@')?;
    let is_elsewhere = !who.contains(char::is_whitespace) && host != this_host;

    (is_elsewhere && path.starts_with(['/', '~'])).then_some(path)
}

fn there(connection: &Connection, path: &str) -> OsString {
    format!("{}:{path}", connection.address_of_a_transfer()).into()
}

fn started_by(name: &str, args: Vec<OsString>) -> Result<Program, Refusal> {
    Ok(Program {
        path: if is_sandboxed() {
            name.into()
        } else {
            on_the_path(OsStr::new(name)).ok_or(Refusal::SshMissing)?
        },
        args,
        environment: Vec::new(),
    })
}

fn from_home(path: &str) -> &str {
    if path == "~" {
        return "";
    }

    path.strip_prefix("~/").unwrap_or(path)
}

fn as_a_folder(folder: Option<&str>) -> String {
    match from_home(folder.unwrap_or_default()).trim_end_matches('/') {
        "" if folder.is_some_and(|folder| folder.starts_with('/')) => "/".to_owned(),
        "" => String::new(),
        folder => format!("{folder}/"),
    }
}

fn taken_as_it_is(path: &str) -> String {
    let mut taken = String::with_capacity(path.len());

    for letter in path.chars() {
        if "*?[]{}\\".contains(letter) {
            taken.push('\\');
        }

        taken.push(letter);
    }

    taken
}

pub fn place_to_fetch(path: &str, taken: &[PathBuf]) -> Option<PathBuf> {
    let home = env::home_dir()?;
    let config = env::var_os("XDG_CONFIG_HOME").map_or_else(|| home.join(".config"), PathBuf::from);

    let folder = folder_for_downloads(&config, &home);

    fs::create_dir_all(&folder).ok()?;
    free_place(&folder, path, taken)
}

fn folder_for_downloads(config: &Path, home: &Path) -> PathBuf {
    let mut said = String::new();

    if let Ok(file) = File::open(config.join("user-dirs.dirs")) {
        let _ = file.take(LONGEST_FILE).read_to_string(&mut said);
    }

    said.lines()
        .filter_map(|line| line.trim().strip_prefix("XDG_DOWNLOAD_DIR="))
        .map(|folder| folder.trim_matches('"'))
        .map(|folder| match folder.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(folder),
        })
        .find(|folder| folder.is_absolute())
        .unwrap_or_else(|| home.join("Downloads"))
}

fn free_place(folder: &Path, path: &str, taken: &[PathBuf]) -> Option<PathBuf> {
    const MOST_TRIED: usize = 1000;

    let name: String = last_part(path)
        .chars()
        .filter(|letter| !letter.is_control())
        .take(LONGEST_NAME)
        .collect();
    let name = name.trim_start_matches(['.', '~']);
    let name = if name.is_empty() { "download" } else { name };

    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() => (stem, format!(".{ending}")),
        _ => (name, String::new()),
    };

    (1..=MOST_TRIED)
        .map(|count| match count {
            1 => folder.join(name),
            count => folder.join(format!("{stem} ({count}){ending}")),
        })
        .find(|place| !taken.contains(place) && place.symlink_metadata().is_err())
}

#[cfg(test)]
mod tests {
    use std::{env, ffi::OsString, fs, path::PathBuf, process};

    use super::{
        Transfer, arguments_of_sftp, folder_for_downloads, folder_in_a_title, free_place, joined,
        taken_as_it_is,
    };
    use crate::remote::Connection;

    fn connection(line: &str) -> Connection {
        let arguments: Vec<OsString> = line.split(' ').map(OsString::from).collect();

        Connection::as_started(&arguments).unwrap()
    }

    fn args(transfer: &Transfer, line: &str) -> Vec<String> {
        transfer
            .arguments(&connection(line))
            .into_iter()
            .map(|arg| arg.into_string().unwrap())
            .collect()
    }

    #[test]
    fn files_go_to_the_folder_by_the_options_of_the_connection() {
        let send = Transfer::Send {
            files: vec![PathBuf::from("/tmp/-a b"), PathBuf::from("/tmp/c:d")],
            to: Some("~/src".to_owned()),
        };

        assert_eq!(
            args(&send, "ssh -A -p 2222 -i key -l me -L 80:x:80 box"),
            [
                "-s",
                "-r",
                "-o",
                "Port=2222",
                "-i",
                "key",
                "-o",
                "User=me",
                "--",
                "/tmp/-a b",
                "/tmp/c:d",
                "box:src/"
            ]
        );
    }

    #[test]
    fn what_is_fetched_is_one_path_and_no_pattern() {
        let fetch = Transfer::Fetch {
            path: "/srv/a*[1].log; reboot".to_owned(),
            into: PathBuf::from("/home/me/Downloads/a.log"),
        };

        assert_eq!(
            args(&fetch, "ssh me@::1")[2..],
            [
                "--",
                "me@[::1]:/srv/a\\*\\[1\\].log; reboot",
                "/home/me/Downloads/a.log"
            ]
        );
        assert_eq!(taken_as_it_is("~/a"), "~/a");
    }

    #[test]
    fn sftp_begins_in_the_folder_of_the_pane() {
        assert_eq!(
            arguments_of_sftp(&connection("ssh box"), Some("~/src")),
            ["--", "box:src"]
        );
    }

    #[test]
    fn a_folder_is_read_out_of_the_title_of_a_prompt_alone() {
        assert_eq!(folder_in_a_title("me@box: ~/src", "here"), Some("~/src"));
        assert_eq!(folder_in_a_title("me@box:/srv", "here"), Some("/srv"));

        for other in [
            "box: ~/src",
            "note to me@x: /a",
            "me@box: vim",
            "me@here: ~/src",
            "12:30",
        ] {
            assert_eq!(folder_in_a_title(other, "here"), None, "{other}");
        }
    }

    #[test]
    fn a_path_is_found_from_the_folder_it_was_seen_in() {
        assert_eq!(joined(Some("~/src/"), "./a.txt"), "~/src/a.txt");
        assert_eq!(joined(Some("/srv"), "/etc/hosts"), "/etc/hosts");
        assert_eq!(joined(None, "a.txt"), "a.txt");
    }

    #[test]
    fn a_download_replaces_nothing_and_stays_in_its_folder() {
        let folder = env::temp_dir().join(format!("vibeterm-fetch-{}", process::id()));

        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.tar.gz"), "").unwrap();
        fs::write(
            folder.join("user-dirs.dirs"),
            "XDG_DOWNLOAD_DIR=\"$HOME/Got\"\n",
        )
        .unwrap();

        let place = |path: &str| {
            let place = free_place(&folder, path, &[folder.join("b.log")]).unwrap();

            assert_eq!(place.parent(), Some(folder.as_path()));
            place.file_name().unwrap().to_str().unwrap().to_owned()
        };

        assert_eq!(place("/srv/a.tar.gz"), "a.tar (2).gz");
        assert_eq!(place("/srv/b.log"), "b (2).log");
        assert_eq!(place("/srv/.."), "download");
        assert_eq!(place("/srv/.bashrc"), "bashrc");
        assert_eq!(place("logs/"), "logs");
        assert_eq!(
            folder_for_downloads(&folder, "/home/me".as_ref()),
            PathBuf::from("/home/me/Got")
        );
        assert_eq!(
            folder_for_downloads("/nowhere".as_ref(), "/home/me".as_ref()),
            PathBuf::from("/home/me/Downloads")
        );

        fs::remove_dir_all(&folder).unwrap();
    }
}
