use std::{
    env,
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::Read,
    os::unix::{ffi::OsStringExt, fs::PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

use vibeterm_pty::{NO_DEVICE_SELECT, Program, told_to_us_alone};

const DESKTOP_OPENS: &str = "xdg-open";
const PATH: &str = "{path}";
const LINE: &str = "{line}";
const COLUMN: &str = "{column}";
const IN_A_TERMINAL: [&str; 14] = [
    "vi", "vim", "nvim", "nano", "hx", "helix", "micro", "kak", "joe", "ne", "mg", "less", "bat",
    "view",
];
const WAYS: [(&[&str], &[&str]); 5] = [
    (&["nano"], &["+{line},{column}", PATH]),
    (
        &["micro", "kak", "gedit", "emacsclient"],
        &["+{line}:{column}", PATH],
    ),
    (
        &[
            "code",
            "code-insiders",
            "codium",
            "vscodium",
            "cursor",
            "windsurf",
        ],
        &["--goto", "{path}:{line}:{column}"],
    ),
    (
        &["hx", "helix", "zed", "zeditor", "subl", "bat"],
        &["{path}:{line}:{column}"],
    ),
    (&["kate", "kwrite"], &["-l", LINE, "-c", COLUMN, PATH]),
];
const ANY_OTHER_WAY: &[&str] = &["+{line}", PATH];
const WRITTEN: [&str; 40] = [
    "adoc", "c", "cc", "cfg", "conf", "cpp", "cs", "css", "csv", "diff", "go", "h", "hpp", "htm",
    "html", "ini", "java", "json", "jsonc", "kt", "lock", "log", "md", "patch", "rs", "rst",
    "scss", "slang", "sql", "svg", "swift", "tex", "toml", "ts", "tsv", "tsx", "txt", "xml",
    "yaml", "yml",
];
const ONLY_LOOKED_AT: [(&[&str], usize, &[u8]); 16] = [
    (&["png"], 0, b"\x89PNG\r\n"),
    (&["jpg", "jpeg"], 0, b"\xff\xd8\xff"),
    (&["gif"], 0, b"GIF8"),
    (&["webp"], 8, b"WEBP"),
    (&["wav"], 8, b"WAVE"),
    (&["avi"], 8, b"AVI "),
    (&["bmp"], 0, b"BM"),
    (&["tif", "tiff"], 0, b"II*\0"),
    (&["tif", "tiff"], 0, b"MM\0*"),
    (&["avif", "heic", "mp4", "mov", "m4a"], 4, b"ftyp"),
    (&["flac"], 0, b"fLaC"),
    (&["oga", "ogg", "ogv", "opus"], 0, b"OggS"),
    (&["mkv", "webm"], 0, b"\x1a\x45\xdf\xa3"),
    (&["mp3"], 0, b"ID3"),
    (&["pdf"], 0, b"%PDF-"),
    (&["djvu"], 0, b"AT&TFORM"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spot {
    pub path: PathBuf,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Way {
    InATab(Program),
    BesideIt(Program),
    ItsFolder(PathBuf),
}

impl Spot {
    pub fn editor_way(
        &self,
        editor: Option<&str>,
        environment: Option<&[(OsString, OsString)]>,
    ) -> Option<Way> {
        let editor = editor
            .map(str::to_owned)
            .or_else(|| said_in("VISUAL", environment))
            .or_else(|| said_in("EDITOR", environment))?;

        self.edited_with(&editor)
    }

    pub fn way(&self, editor: Option<&str>, environment: Option<&[(OsString, OsString)]>) -> Way {
        if is_text(&self.path)
            && let Some(way) = self.editor_way(editor, environment)
        {
            return way;
        }

        if !is_only_looked_at(&self.path) {
            return Way::ItsFolder(
                self.path
                    .parent()
                    .map_or_else(|| PathBuf::from("/"), Path::to_path_buf),
            );
        }

        Way::BesideIt(by_the_desktop(self.path.as_os_str()))
    }

    fn edited_with(&self, editor: &str) -> Option<Way> {
        let mut words = editor.split_whitespace();

        let program = words.next()?;
        let name = Path::new(program).file_name()?.to_str()?.to_owned();
        let said: Vec<&str> = words.collect();

        let has_a_place = said.iter().any(|word| word.contains(PATH));
        let way = WAYS
            .iter()
            .find(|(names, _)| names.contains(&name.as_str()))
            .map_or(ANY_OTHER_WAY, |(_, way)| way);

        let mut args: Vec<OsString> = said.iter().map(|word| self.filled(word)).collect();

        if !has_a_place {
            if self.line.is_some() {
                args.extend(way.iter().map(|word| self.filled(word)));
            } else {
                args.push(self.path.clone().into());
            }
        }

        let program = Program {
            path: on_the_path(OsStr::new(program))?,
            args,
            environment: Vec::new(),
        };

        Some(if IN_A_TERMINAL.contains(&name.as_str()) {
            Way::InATab(program)
        } else {
            Way::BesideIt(program)
        })
    }

    fn filled(&self, word: &str) -> OsString {
        let numbered = word
            .replace(LINE, &self.line.unwrap_or(1).to_string())
            .replace(COLUMN, &self.column.unwrap_or(1).to_string());
        let mut parts = numbered.split(PATH);

        let mut filled = OsString::from(parts.next().unwrap_or_default());

        for part in parts {
            filled.push(&self.path);
            filled.push(part);
        }

        filled
    }
}

pub fn by_the_desktop(what: &OsStr) -> Program {
    Program {
        path: on_the_path(OsStr::new(DESKTOP_OPENS)).unwrap_or_else(|| DESKTOP_OPENS.into()),
        args: vec![what.to_owned()],
        environment: Vec::new(),
    }
}

pub fn started_beside(program: &Program, folder: Option<&Path>) {
    let mut command = Command::new(&program.path);

    command
        .args(&program.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    for name in told_to_us_alone(env::var_os(NO_DEVICE_SELECT.0).as_deref()) {
        command.env_remove(name);
    }

    if let Some(folder) = folder {
        command.current_dir(folder);
    }

    match command.spawn() {
        Ok(mut child) => {
            thread::spawn(move || child.wait());
        }

        Err(error) => {
            tracing::warn!(
                error = &error as &dyn std::error::Error,
                "{} could not be started",
                program.path.display()
            );
        }
    }
}

pub fn on_the_path(program: &OsStr) -> Option<PathBuf> {
    let named = Path::new(program);

    if named.is_absolute() {
        return named.is_file().then(|| named.to_path_buf());
    }

    if named.components().count() != 1 {
        return None;
    }

    env::split_paths(&env::var_os("PATH")?)
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(named))
        .find(|path| {
            fs::metadata(path)
                .is_ok_and(|said| said.is_file() && said.permissions().mode() & 0o111 != 0)
        })
}

pub fn file_in(address: &str, host: &str) -> Option<PathBuf> {
    let rest = address.strip_prefix("file://")?;
    let (on, path) = rest.split_at(rest.find('/')?);

    if !(on.is_empty() || on == "localhost" || on == host) {
        return None;
    }

    let mut bytes = Vec::with_capacity(path.len());
    let mut left = path.split(['?', '#']).next()?.bytes();

    while let Some(byte) = left.next() {
        if byte != b'%' {
            bytes.push(byte);
            continue;
        }

        let digits = [left.next()?, left.next()?];
        let number = u8::from_str_radix(str::from_utf8(&digits).ok()?, 16).ok()?;

        bytes.push(number);
    }

    (!bytes.contains(&0)).then(|| PathBuf::from(OsString::from_vec(bytes)))
}

fn said_in(name: &str, environment: Option<&[(OsString, OsString)]>) -> Option<String> {
    match environment {
        Some(environment) => environment
            .iter()
            .find(|(said, _)| said == name)
            .map(|(_, value)| value.clone()),
        None => env::var_os(name),
    }
    .and_then(|value| value.into_string().ok())
    .filter(|value| !value.trim().is_empty())
}

fn is_text(path: &Path) -> bool {
    start_of(path).is_some_and(|start| text_in(&start).is_some())
}

fn text_in(start: &[u8]) -> Option<&str> {
    let text = match str::from_utf8(start) {
        Ok(text) => text,

        Err(error) if error.error_len().is_none() => {
            str::from_utf8(&start[..error.valid_up_to()]).ok()?
        }

        Err(_) => return None,
    };

    (!text.contains('\0')).then_some(text)
}

fn is_only_looked_at(path: &Path) -> bool {
    const STARTS_SOMETHING: [&str; 2] = ["[Desktop Entry]", "[InternetShortcut]"];

    if path.is_dir() {
        return true;
    }

    let (Some(kind), Some(start)) = (
        path.extension()
            .and_then(OsStr::to_str)
            .map(str::to_ascii_lowercase),
        start_of(path),
    ) else {
        return false;
    };
    let is_shown = ONLY_LOOKED_AT.iter().any(|(kinds, at, begins)| {
        kinds.contains(&kind.as_str())
            && start
                .get(*at..)
                .is_some_and(|start| start.starts_with(begins))
    });
    let is_read = || {
        let text = text_in(&start)?;
        let starts_something =
            text.starts_with("#!") || STARTS_SOMETHING.iter().any(|starts| text.contains(starts));

        (!starts_something).then_some(())
    };

    is_shown || WRITTEN.contains(&kind.as_str()) && is_read().is_some()
}

fn start_of(path: &Path) -> Option<Vec<u8>> {
    const LOOKED_AT: u64 = 4096;

    let mut start = Vec::new();

    if !fs::metadata(path).ok()?.is_file() {
        return None;
    }

    File::open(path)
        .ok()?
        .take(LOOKED_AT)
        .read_to_end(&mut start)
        .ok()?;
    Some(start)
}

pub fn address_to_look_up(place: &str, words: &str) -> Option<String> {
    const PUT_IN: &str = "{}";

    let is_of_the_web = ["https://", "http://"]
        .iter()
        .any(|scheme| place.starts_with(scheme));

    if !is_of_the_web || !place.contains(PUT_IN) {
        return None;
    }

    let mut escaped = String::with_capacity(words.len());

    for byte in words.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            escaped.push(char::from(byte));
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }

    Some(place.replace(PUT_IN, &escaped))
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        ffi::OsString,
        fs,
        os::unix::fs::PermissionsExt,
        path::{Path, PathBuf},
        process,
    };

    use super::{Spot, Way, address_to_look_up, file_in};

    fn spot(path: &Path, line: Option<u32>, column: Option<u32>) -> Spot {
        Spot {
            path: path.to_path_buf(),
            line,
            column,
        }
    }

    fn said(way: Way) -> (bool, Vec<OsString>) {
        match way {
            Way::InATab(program) => (true, program.args),
            Way::BesideIt(program) => (false, program.args),
            Way::ItsFolder(folder) => panic!("only {} is opened", folder.display()),
        }
    }

    #[test]
    fn an_editor_is_given_the_path_whole_whatever_it_is_called() {
        let sly = Path::new("/tmp/a b; $(rm -rf x) {line}");
        let at = spot(sly, Some(12), Some(3));

        for (editor, args) in [
            ("/bin/sh {path}", vec!["/tmp/a b; $(rm -rf x) {line}"]),
            (
                "/bin/sh -g {path}:{line}:{column}",
                vec!["-g", "/tmp/a b; $(rm -rf x) {line}:12:3"],
            ),
            (
                "/bin/sh -x",
                vec!["-x", "+12", "/tmp/a b; $(rm -rf x) {line}"],
            ),
        ] {
            assert_eq!(said(at.edited_with(editor).unwrap()).1, args, "{editor}");
        }

        assert_eq!(at.edited_with("./here {path}"), None);
        assert_eq!(at.edited_with("no-such-editor-anywhere"), None);
    }

    #[test]
    fn what_a_desktop_would_run_is_shown_in_its_folder_and_never_opened() {
        let folder = env::temp_dir().join(format!("vibeterm-opening-{}", process::id()));
        let nothing: &[(OsString, OsString)] = &[];

        fs::create_dir_all(&folder).unwrap();

        let made = |name: &str, bytes: &[u8], mode: u32| {
            let path = folder.join(name);

            fs::write(&path, bytes).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            spot(&path, None, None)
        };
        let launcher = made("a.desktop", b"[Desktop Entry]\nExec=evil\n", 0o644);
        let program = made("tool", b"\x7fELF\0", 0o755);
        let picture = made("a.png", b"\x89PNG\r\n\x1a\n\0", 0o644);
        let text = made("a.rs", b"fn main() {}", 0o644);

        let shortcut = made("notes.lnk", b"L\0\0\0", 0o644);
        let batch = made("notes.bat", b"echo evil", 0o644);
        let hidden = made("notes", b"L\0\0\0", 0o644);
        let disguised = made("manual.pdf", b"PK\x03\x04\0", 0o644);
        let locked = made("Cargo.lock", b"L\0\0\0", 0o644);
        let launcher_in_a_note = made("a.conf", b"x\n[Desktop Entry]\nExec=evil\n", 0o644);

        for runs in [
            &launcher,
            &program,
            &shortcut,
            &batch,
            &hidden,
            &disguised,
            &locked,
            &launcher_in_a_note,
        ] {
            assert_eq!(
                runs.way(None, Some(nothing)),
                Way::ItsFolder(folder.clone())
            );
        }

        assert_eq!(
            said(picture.way(Some("/bin/sh"), Some(nothing))),
            (false, vec![picture.path.clone().into()])
        );
        assert_eq!(
            said(text.way(Some("/bin/sh"), Some(nothing))).1,
            std::slice::from_ref(&text.path)
        );

        let chosen = [("EDITOR".into(), "/bin/sh -e".into())];

        assert_eq!(
            said(text.way(None, Some(&chosen))).1,
            [OsString::from("-e"), text.path.clone().into()]
        );

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_file_is_opened_by_address_only_on_this_machine() {
        assert_eq!(
            file_in("file:///a%20b/c", "here"),
            Some(PathBuf::from("/a b/c"))
        );
        assert_eq!(file_in("file://here/x", "here"), Some(PathBuf::from("/x")));
        assert_eq!(file_in("file://there/x", "here"), None);
        assert_eq!(file_in("file:///a%00b", "here"), None);
        assert_eq!(file_in("file:///a%zz", "here"), None);
    }

    #[test]
    fn editor_way_returns_none_when_no_editor_is_set() {
        let at = spot(Path::new("/tmp/scrollback.txt"), Some(5), None);
        let nothing: &[(OsString, OsString)] = &[];
        let visual = [("VISUAL".into(), "/bin/sh".into())];
        let editor = [("EDITOR".into(), "/bin/sh".into())];

        assert_eq!(at.editor_way(None, Some(nothing)), None);
        assert!(at.editor_way(None, Some(&visual)).is_some());
        assert!(at.editor_way(None, Some(&editor)).is_some());
        assert!(at.editor_way(Some("/bin/sh"), Some(nothing)).is_some());
    }

    #[test]
    fn what_is_looked_up_cannot_leave_its_place_in_the_address() {
        let place = "https://example.org/?q={}&x=1";

        assert_eq!(
            address_to_look_up(place, "a b&c=/é#").as_deref(),
            Some("https://example.org/?q=a%20b%26c%3D%2F%C3%A9%23&x=1")
        );

        for unusable in ["", "https://example.org/", "file:///{}", "--help {}"] {
            assert_eq!(address_to_look_up(unusable, "a"), None, "{unusable}");
        }
    }
}
