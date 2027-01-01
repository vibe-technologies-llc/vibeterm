use std::{
    env,
    ffi::{OsStr, OsString},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Write},
    iter,
    net::Shutdown,
    os::unix::{
        ffi::{OsStrExt, OsStringExt},
        fs::MetadataExt,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use parking_lot::Mutex;
use rustix::{net::sockopt::socket_peercred, process::getuid};
use vibeterm_config::{Overrides, Start};
use vibeterm_core::GridSize;
use vibeterm_pty::Program;

use crate::{
    cli::Cells,
    error::{Error, Result},
    house::{House, Opening},
    places::Places,
    scrollback::{DirRefusal, open_closed_dir},
    telling::{
        FrameError, KIND_ASK, KIND_LAUNCH, KIND_WELCOME, KIND_WRONG_VERSION, MOST_CONTROL_BYTES,
        MOST_PEERS, PROTOCOL_VERSION, handle_ask, read_body, read_header, write_frame,
        write_too_many_peers, write_wrong_version,
    },
};

const ITSELF: &str = "/proc/self/exe";
const DOOR: &str = "vibeterm-";
const OF_A_DOOR: &str = ".sock";
const TOKEN: &str = "XDG_ACTIVATION_TOKEN";
const LONGEST_SILENCE: Duration = Duration::from_secs(2);
const MOST_BYTES: usize = 8 << 20;
const END: u8 = 0;
const UNTOLD: i32 = 0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Launch {
    pub folder: Option<PathBuf>,
    pub execute: Vec<OsString>,
    pub token: Option<String>,
    pub app_id: Option<String>,
    pub title: Option<String>,
    pub size: Option<Cells>,
    pub start: Option<Start>,
    pub options: Overrides,
    pub environment: Vec<(OsString, OsString)>,
}

pub struct Door {
    path: PathBuf,
    made: (u64, u64),
}

#[derive(Clone)]
pub struct Waiter {
    stream: Arc<Mutex<Option<UnixStream>>>,
}

impl Waiter {
    pub fn of(stream: UnixStream) -> Self {
        Self {
            stream: Arc::new(Mutex::new(Some(stream))),
        }
    }

    pub fn tell_why_it_ended(&self, error: &Error) {
        if let Some(mut stream) = self.stream.lock().take() {
            tell_why_it_ended(&mut stream, error);

            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    pub fn hang_up(&self) {
        if let Some(stream) = self.stream.lock().take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

impl Launch {
    pub fn here(
        folder: Option<PathBuf>,
        execute: Vec<OsString>,
        app_id: Option<String>,
        title: Option<String>,
        size: Option<Cells>,
        start: Option<Start>,
        options: Overrides,
    ) -> Self {
        Self {
            folder: folder
                .and_then(|folder| std::path::absolute(folder).ok())
                .or_else(|| env::current_dir().ok()),
            execute,
            token: env::var(TOKEN).ok(),
            app_id: app_id.filter(|app_id| !app_id.is_empty()),
            title: title.filter(|title| !title.is_empty()),
            size,
            start,
            options,
            environment: env::vars_os().filter(|(name, _)| name != TOKEN).collect(),
        }
    }

    pub fn opening(self) -> Opening {
        let mut execute = self.execute.into_iter();

        Opening {
            program: execute.next().map(|path| Program {
                path: path.into(),
                args: execute.collect(),
                environment: Vec::new(),
            }),
            folder: self.folder,
            environment: Some(self.environment.into()),
            token: self.token,
            app_id: self.app_id,
            title: self.title,
            cells: self.size.map(|size| GridSize {
                columns: size.columns,
                rows: size.rows,
            }),
            start: self.start,
            options: Arc::new(self.options),
            ..Opening::default()
        }
    }

    fn written(&self) -> Vec<u8> {
        let mut bytes = Vec::new();

        let mut write = |part: &[u8]| {
            bytes.extend_from_slice(part);
            bytes.push(END);
        };

        write(
            self.folder
                .as_ref()
                .map_or(&[][..], |folder| folder.as_os_str().as_bytes()),
        );
        write(self.token.as_deref().unwrap_or_default().as_bytes());
        write(self.app_id.as_deref().unwrap_or_default().as_bytes());
        write(self.title.as_deref().unwrap_or_default().as_bytes());
        write(
            self.size
                .map(|size| size.to_string())
                .unwrap_or_default()
                .as_bytes(),
        );
        write(self.start.map_or("", spelled).as_bytes());
        write(self.options.written().count().to_string().as_bytes());

        for option in self.options.written() {
            write(option.as_bytes());
        }

        write(self.execute.len().to_string().as_bytes());

        for argument in &self.execute {
            write(argument.as_bytes());
        }

        for (name, value) in &self.environment {
            write(name.as_bytes());
            write(value.as_bytes());
        }

        bytes
    }

    fn read(bytes: &[u8]) -> Option<Self> {
        let mut parts = bytes.strip_suffix(&[END])?.split(|byte| *byte == END);
        let owned = |part: &[u8]| OsString::from_vec(part.to_vec());

        let folder = Some(parts.next()?).filter(|folder| !folder.is_empty());
        let token = String::from_utf8(parts.next()?.to_vec()).ok()?;
        let app_id = String::from_utf8(parts.next()?.to_vec()).ok()?;
        let title = String::from_utf8(parts.next()?.to_vec()).ok()?;
        let size = match std::str::from_utf8(parts.next()?).ok()? {
            "" => None,
            text => Some(text.parse::<Cells>().ok()?),
        };
        let start = match std::str::from_utf8(parts.next()?).ok()? {
            "" => None,
            text => Some(
                [Start::Window, Start::Maximized, Start::FullScreen]
                    .into_iter()
                    .find(|start| spelled(*start) == text)?,
            ),
        };
        let count: usize = std::str::from_utf8(parts.next()?).ok()?.parse().ok()?;
        let options = parts
            .by_ref()
            .take(count)
            .map(|option| String::from_utf8(option.to_vec()).ok())
            .collect::<Option<Vec<_>>>()
            .filter(|options| options.len() == count)?;
        let options = Overrides::said(&options).ok()?;
        let count: usize = std::str::from_utf8(parts.next()?).ok()?.parse().ok()?;

        options.of_one_window().ok()?;

        let execute: Vec<OsString> = parts.by_ref().take(count).map(owned).collect();

        if execute.len() != count {
            return None;
        }

        let mut environment = Vec::new();

        while let Some(name) = parts.next() {
            environment.push((owned(name), owned(parts.next()?)));
        }

        Some(Self {
            folder: folder.map(|folder| PathBuf::from(OsStr::from_bytes(folder))),
            execute,
            token: Some(token).filter(|token| !token.is_empty()),
            app_id: Some(app_id).filter(|app_id| !app_id.is_empty()),
            title: Some(title).filter(|title| !title.is_empty()),
            size,
            start,
            options,
            environment,
        })
    }
}

const fn spelled(start: Start) -> &'static str {
    match start {
        Start::Window => "window",
        Start::Maximized => "maximized",
        Start::FullScreen => "full-screen",
    }
}

pub fn door(places: &Places) -> Option<PathBuf> {
    let folder = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;
    let itself = fs::metadata(ITSELF).ok()?;
    let mut hasher = DefaultHasher::new();

    (
        itself.dev(),
        itself.ino(),
        itself.size(),
        itself.mtime(),
        itself.mtime_nsec(),
    )
        .hash(&mut hasher);
    env::var_os("WAYLAND_DISPLAY").hash(&mut hasher);
    std::path::absolute(&places.config).ok()?.hash(&mut hasher);
    places.themes.hash(&mut hasher);

    folder
        .is_absolute()
        .then(|| folder.join(format!("{DOOR}{:016x}{OF_A_DOOR}", hasher.finish())))
}

pub(crate) fn is_door_folder_trusted(door: &Path) -> bool {
    let Some(folder) = door.parent() else {
        return false;
    };

    match open_closed_dir(folder) {
        Ok(_) => true,

        Err(DirRefusal::NotOwned) => {
            tracing::warn!(
                "refusing socket in {}: folder is not owned by this user",
                folder.display()
            );
            false
        }

        Err(DirRefusal::OpenToOthers { mode }) => {
            tracing::warn!(
                "refusing socket in {}: folder mode {:o} is open to others",
                folder.display(),
                mode
            );
            false
        }

        Err(DirRefusal::Io(error)) => {
            tracing::warn!(
                error = &error as &dyn std::error::Error,
                "refusing socket in {}",
                folder.display()
            );
            false
        }
    }
}

pub(crate) fn is_peer_ours(stream: &UnixStream) -> bool {
    match socket_peercred(stream) {
        Ok(cred) if cred.uid == getuid() => true,

        Ok(cred) => {
            tracing::warn!("refusing socket peer owned by uid {}", cred.uid.as_raw());
            false
        }

        Err(error) => {
            let error = io::Error::from(error);

            tracing::warn!(
                error = &error as &dyn std::error::Error,
                "could not check socket peer credentials"
            );
            false
        }
    }
}

pub fn joined(door: &PathBuf, launch: &Launch) -> Result<bool> {
    if !is_door_folder_trusted(door) {
        return Ok(false);
    }

    let Ok(mut stream) = UnixStream::connect(door) else {
        return Ok(false);
    };

    if !is_peer_ours(&stream) {
        return Ok(false);
    }

    if let Err(error) = asked(&mut stream, launch) {
        tracing::info!(
            error = &error as &dyn std::error::Error,
            "the running vibeterm did not answer"
        );
        return Ok(false);
    }

    if let Some(program) = launch.execute.first() {
        let _ = stream.set_read_timeout(None);

        until_it_ends(&mut stream, program)?;
    }

    Ok(true)
}

fn until_it_ends(stream: &mut UnixStream, program: &OsStr) -> Result<()> {
    let mut code = [0; size_of::<i32>()];

    if stream.read_exact(&mut code).is_err() {
        return Ok(());
    }

    let program = PathBuf::from(program);

    Err(match i32::from_ne_bytes(code) {
        UNTOLD => Error::NotRunThere { program },
        code => Error::NotStartedThere {
            program,
            source: io::Error::from_raw_os_error(code),
        },
    })
}

pub fn tell_why_it_ended(stream: &mut UnixStream, error: &Error) {
    let code = iter::successors(Some(error as &dyn std::error::Error), |error| {
        error.source()
    })
    .find_map(|error| error.downcast_ref::<io::Error>()?.raw_os_error())
    .unwrap_or(UNTOLD);

    let _ = stream.write_all(&code.to_ne_bytes());
}

fn asked(stream: &mut UnixStream, launch: &Launch) -> io::Result<()> {
    stream.set_read_timeout(Some(LONGEST_SILENCE))?;
    stream.set_write_timeout(Some(LONGEST_SILENCE))?;
    write_frame(stream, KIND_LAUNCH, &launch.written())?;

    let header = read_header(stream).map_err(frame_to_io)?;

    if header.version != PROTOCOL_VERSION
        || header.kind == KIND_WRONG_VERSION
        || header.kind != KIND_WELCOME
    {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }

    Ok(())
}

fn frame_to_io(error: FrameError) -> io::Error {
    match error {
        FrameError::Io(source) => source,
        FrameError::BadMagic | FrameError::TooLong => io::Error::from(io::ErrorKind::InvalidData),
    }
}

impl Door {
    fn at(path: PathBuf) -> Option<Self> {
        let made = made_at(&path)?;

        Some(Self { path, made })
    }

    pub fn close(self) {
        if made_at(&self.path) == Some(self.made) {
            let _ = fs::remove_file(self.path);
        }
    }
}

fn made_at(path: &Path) -> Option<(u64, u64)> {
    fs::symlink_metadata(path)
        .ok()
        .map(|made| (made.dev(), made.ino()))
}

fn is_a_door(path: &Path) -> bool {
    let name = path.file_name().and_then(OsStr::to_str);

    name.is_some_and(|name| name.starts_with(DOOR) && name.ends_with(OF_A_DOOR))
}

fn clear_doors_no_one_answers_at(folder: &Path) {
    let doors = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| is_a_door(path));

    for door in doors {
        let is_left = UnixStream::connect(&door)
            .is_err_and(|error| error.kind() == io::ErrorKind::ConnectionRefused);

        if is_left {
            let _ = fs::remove_file(door);
        }
    }
}

struct PeerGuard {
    in_flight: Arc<AtomicUsize>,
}

impl Drop for PeerGuard {
    fn drop(&mut self) {
        self.in_flight.fetch_sub(1, Ordering::AcqRel);
    }
}

pub fn answer_at(path: PathBuf, house: Arc<House>) -> Option<Door> {
    if !is_door_folder_trusted(&path) {
        return None;
    }

    if let Some(folder) = path.parent() {
        clear_doors_no_one_answers_at(folder);
    }

    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,

        Err(error) => {
            tracing::info!(
                error = &error as &dyn std::error::Error,
                "later launches will not join this one"
            );
            return None;
        }
    };
    let door = Door::at(path);
    let in_flight = Arc::new(AtomicUsize::new(0));

    thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let previous = in_flight.fetch_add(1, Ordering::AcqRel);

            if previous >= MOST_PEERS {
                in_flight.fetch_sub(1, Ordering::AcqRel);

                let _ = write_too_many_peers(&mut stream);

                continue;
            }

            let house = Arc::clone(&house);
            let guard = PeerGuard {
                in_flight: Arc::clone(&in_flight),
            };

            thread::spawn(move || {
                let _guard = guard;

                if let Err(error) = let_in(stream, &house) {
                    tracing::info!(
                        error = &error as &dyn std::error::Error,
                        "a peer could not be heard"
                    );
                }
            });
        }
    });

    door
}

fn opening_for(launch: Launch, stream: &UnixStream) -> io::Result<Opening> {
    let waited_for_by = (!launch.execute.is_empty())
        .then(|| stream.try_clone().map(Waiter::of))
        .transpose()?;

    Ok(Opening {
        waited_for_by,
        ..launch.opening()
    })
}

fn let_in(mut stream: UnixStream, house: &Arc<House>) -> io::Result<()> {
    if !is_peer_ours(&stream) {
        return Err(io::Error::from(io::ErrorKind::PermissionDenied));
    }

    stream.set_read_timeout(Some(LONGEST_SILENCE))?;
    stream.set_write_timeout(Some(LONGEST_SILENCE))?;

    let header = read_header(&mut stream).map_err(frame_to_io)?;

    if header.version != PROTOCOL_VERSION {
        let _ = write_wrong_version(&mut stream);

        return Ok(());
    }

    match header.kind {
        KIND_LAUNCH => {
            let bytes = read_body(&mut stream, header.length, MOST_BYTES).map_err(frame_to_io)?;
            let launch = Launch::read(&bytes).ok_or(io::ErrorKind::InvalidData)?;
            let opening = opening_for(launch, &stream)?;
            let opened = house.open(opening);

            if opened.is_some() {
                write_frame(&mut stream, KIND_WELCOME, &[])?;
            }

            Ok(())
        }

        KIND_ASK => {
            let bytes =
                read_body(&mut stream, header.length, MOST_CONTROL_BYTES).map_err(frame_to_io)?;

            handle_ask(&mut stream, &bytes, house)
        }

        _ => Err(io::Error::from(io::ErrorKind::InvalidData)),
    }
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsStr,
        fs, io,
        os::unix::{
            fs::{PermissionsExt, symlink},
            net::{UnixListener, UnixStream},
        },
        path::{Path, PathBuf},
        process,
    };

    use rustix::process::getuid;
    use vibeterm_config::{Overrides, Start};

    use super::{
        Door, Launch, Waiter, clear_doors_no_one_answers_at, is_door_folder_trusted, is_peer_ours,
        joined, opening_for, tell_why_it_ended, until_it_ends,
    };
    use crate::error::Error;

    #[test]
    fn only_a_door_no_one_answers_at_is_cleared() {
        let folder = std::env::temp_dir().join(format!("vibeterm-doors-{}", process::id()));
        let left = folder.join("vibeterm-0.sock");
        let open = folder.join("vibeterm-1.sock");
        let of_another = folder.join("other.sock");

        fs::create_dir_all(&folder).unwrap();

        let answering = UnixListener::bind(&open).unwrap();

        drop(UnixListener::bind(&left).unwrap());
        drop(UnixListener::bind(&of_another).unwrap());
        clear_doors_no_one_answers_at(&folder);

        assert!(!left.exists() && open.exists() && of_another.exists());

        drop(answering);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_door_is_closed_only_by_who_made_it() {
        let path = std::env::temp_dir().join(format!("vibeterm-{}.door", process::id()));
        let first = UnixListener::bind(&path).unwrap();
        let door = Door::at(path.clone()).unwrap();

        fs::remove_file(&path).unwrap();

        let second = UnixListener::bind(&path).unwrap();

        door.close();

        assert!(path.exists());

        Door::at(path.clone()).unwrap().close();

        assert!(!path.exists());

        drop((first, second));
    }

    #[test]
    fn a_launch_is_heard_as_it_was_said() {
        let whole = Launch {
            folder: Some(PathBuf::from("/a folder")),
            execute: vec!["ssh".into(), String::new().into(), "host\nname".into()],
            token: Some("token".to_owned()),
            app_id: Some("org.example.term".to_owned()),
            title: Some("Notes".to_owned()),
            size: Some("120x36".parse().unwrap()),
            start: Some(Start::FullScreen),
            options: Overrides::said(&["theme=nord", "send.\"ctrl+=\"=two\nlines"]).unwrap(),
            environment: vec![
                ("PATH".into(), "/bin:/usr/bin".into()),
                ("EMPTY".into(), "".into()),
            ],
        };

        for launch in [whole, Launch::default()] {
            assert_eq!(Launch::read(&launch.written()), Some(launch));
        }
    }

    #[test]
    fn a_launch_with_a_bad_size_from_the_socket_is_refused() {
        for bad in ["1x10", "1001x10", "10x0", "10x1001", "wide"] {
            let packet = format!("\0\0\0\0{bad}\0\00\00\0");

            assert_eq!(Launch::read(packet.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn a_launch_with_what_no_window_may_be_told_is_refused() {
        let heard = |start: &str, option: &str| {
            let packet = format!("\0\0\0\0\0{start}\01\0{option}\00\0");

            Launch::read(packet.as_bytes())
        };

        assert!(heard("maximized", "theme=nord").is_some());
        assert!(heard("minimized", "theme=nord").is_none());
        assert!(heard("", "theme").is_none());
        assert!(heard("", "window.restore=true").is_none());
    }

    #[test]
    fn a_launch_as_an_older_build_wrote_it_is_not_taken_for_one_of_ours() {
        let older = "/a folder\0\0\0\0\x002\0ssh\0host\0PATH\0/bin\0";

        assert_eq!(Launch::read(older.as_bytes()), None);
    }

    #[test]
    fn a_launch_is_told_why_its_program_did_not_start() {
        let program = OsStr::new("nowhere");
        let heard = |error: Option<Error>| {
            let (mut here, mut there) = UnixStream::pair().unwrap();

            if let Some(error) = error {
                tell_why_it_ended(&mut there, &error);
            }

            drop(there);
            until_it_ends(&mut here, program)
        };
        let not_found = Error::WritingATheme {
            path: PathBuf::new(),
            source: io::Error::from_raw_os_error(2),
        };

        assert!(matches!(
            heard(Some(not_found)),
            Err(Error::NotStartedThere { source, .. }) if source.kind() == io::ErrorKind::NotFound
        ));
        assert!(matches!(
            heard(Some(Error::NoHome)),
            Err(Error::NotRunThere { .. })
        ));
        assert!(heard(None).is_ok());
    }

    #[test]
    fn a_launch_cut_short_is_not_heard() {
        let launch = Launch {
            execute: vec!["ssh".into(), "host".into()],
            environment: vec![("PATH".into(), "/bin".into())],
            ..Launch::default()
        };
        let written = launch.written();

        for end in 0..written.len() {
            assert_ne!(Launch::read(&written[..end]), Some(launch.clone()), "{end}");
        }

        assert_eq!(Launch::read(b""), None);
        assert_eq!(Launch::read(b"\0\0many\0"), None);
    }

    #[test]
    fn a_waiter_writes_the_reason_once_even_when_hung_up_after() {
        let (mut here, there) = UnixStream::pair().unwrap();
        let waiter = Waiter::of(there);
        let kept_by_house = waiter.clone();
        let error = Error::WritingATheme {
            path: PathBuf::new(),
            source: io::Error::from_raw_os_error(2),
        };

        waiter.tell_why_it_ended(&error);
        waiter.hang_up();
        kept_by_house.tell_why_it_ended(&Error::NoHome);

        assert!(matches!(
            until_it_ends(&mut here, OsStr::new("nowhere")),
            Err(Error::NotStartedThere { source, .. }) if source.kind() == io::ErrorKind::NotFound
        ));

        let mut extra = Vec::new();

        std::io::Read::read_to_end(&mut here, &mut extra).unwrap();

        assert!(extra.is_empty());
    }

    #[test]
    fn a_launch_without_execute_keeps_no_socket_in_opening() {
        let (_here, there) = UnixStream::pair().unwrap();

        let plain = opening_for(Launch::default(), &there).unwrap();
        let with_execute = opening_for(
            Launch {
                execute: vec!["sh".into()],
                ..Launch::default()
            },
            &there,
        )
        .unwrap();

        assert!(plain.waited_for_by.is_none());
        assert!(with_execute.waited_for_by.is_some());
    }

    #[test]
    fn a_socket_folder_must_be_a_real_private_directory_owned_by_us() {
        let base = std::env::temp_dir().join(format!("vibeterm-door-trust-{}", process::id()));
        let _ = fs::remove_dir_all(&base);
        let private = base.join("private");
        let group_open = base.join("group-open");
        let world_open = base.join("world-open");
        let linked = base.join("linked");

        fs::create_dir_all(&private).unwrap();
        fs::create_dir_all(&group_open).unwrap();
        fs::create_dir_all(&world_open).unwrap();
        fs::set_permissions(&private, fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(&group_open, fs::Permissions::from_mode(0o750)).unwrap();
        fs::set_permissions(&world_open, fs::Permissions::from_mode(0o705)).unwrap();
        symlink(&private, &linked).unwrap();

        assert!(is_door_folder_trusted(&private.join("vibeterm-0.sock")));
        assert!(!is_door_folder_trusted(&group_open.join("vibeterm-0.sock")));
        assert!(!is_door_folder_trusted(&world_open.join("vibeterm-0.sock")));
        assert!(!is_door_folder_trusted(&linked.join("vibeterm-0.sock")));

        if getuid().as_raw() != 0 {
            assert!(!is_door_folder_trusted(Path::new("/vibeterm-0.sock")));
        }

        let untrusted_door = group_open.join("vibeterm-0.sock");
        let listener = UnixListener::bind(&untrusted_door).unwrap();

        assert!(!joined(&untrusted_door, &Launch::default()).unwrap());

        drop(listener);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_connected_socket_pair_of_ours_passes_the_peer_check() {
        let (here, there) = UnixStream::pair().unwrap();

        assert!(is_peer_ours(&here));
        assert!(is_peer_ours(&there));
    }
}
