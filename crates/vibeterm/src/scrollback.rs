use std::{
    env,
    ffi::OsString,
    fs::{self, DirBuilder, File},
    io::{self, Read, Seek, SeekFrom, Write},
    os::{fd::OwnedFd, unix::fs::DirBuilderExt},
    path::{Path, PathBuf},
    process,
    sync::Arc,
    thread,
};

use parking_lot::MutexGuard;
use rustix::{
    fs::{AtFlags, Mode, OFlags, fchmod, fstat, open, openat, unlinkat},
    io::Errno,
    process::{Pid, Uid, getuid, test_kill_process},
};
use vibeterm_vt::{Copying, WhatToCopy};

use crate::{
    news::{Herald, News},
    shell::Shell,
};

const FOLDER: &str = "vibeterm-scrollback";
const FLATPAK_MARK: &str = "/.flatpak-info";
const FLATPAK_FOLDER: &str = "scrollback";
const RANDOM_BYTES: usize = 16;

#[derive(Debug, thiserror::Error)]
pub enum ScrollbackError {
    #[error("XDG_RUNTIME_DIR is not set; refusing to write the scrollback elsewhere")]
    NoRuntimeDir,
    #[error("{} is not owned by this user", path.display())]
    NotOwned { path: PathBuf },
    #[error("could not prepare {}", path.display())]
    PrepareDir {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not create {}", path.display())]
    CreateFile {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not write {}", path.display())]
    WriteFile {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not read random bytes")]
    Random {
        #[source]
        source: io::Error,
    },
}

#[derive(Debug)]
pub struct TempFile(PathBuf);

impl TempFile {
    pub fn new(path: PathBuf) -> Self {
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn remove(&self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        self.remove();
    }
}

#[derive(Debug)]
pub enum ScrollbackReady {
    Ready { file: TempFile, line: Option<u32> },
    NoOutput,
    Failed(ScrollbackError),
}

pub fn remove_what_an_earlier_process_left() {
    remove_leftovers(|pid| pid != process::id() && is_pid_alive(pid));
}

fn remove_leftovers(is_running: impl Fn(u32) -> bool) {
    if let Ok(folder) = folder_from(env::var_os("XDG_RUNTIME_DIR"), env::var_os("FLATPAK_ID")) {
        remove_leftovers_in(&folder, is_running);
    }
}

pub fn copy_to_file(shell: Arc<Shell>, what: WhatToCopy, herald: Herald) {
    let told = herald.clone();
    let started = thread::Builder::new()
        .name("scrollback".to_owned())
        .spawn(move || {
            remove_leftovers(is_pid_alive);

            let ready = write_scrollback(&shell, what);

            told.tell(News::Scrollback(Box::new(ready)));
        });

    if let Err(error) = started {
        herald.tell(News::Scrollback(Box::new(ScrollbackReady::Failed(
            ScrollbackError::WriteFile {
                path: PathBuf::from(FOLDER),
                source: error,
            },
        ))));
    }
}

fn write_scrollback(shell: &Shell, what: WhatToCopy) -> ScrollbackReady {
    let mut copying = Copying::new(what);

    let first = {
        let terminal = shell.terminal();
        let piece = terminal.copy_a_piece(&mut copying);

        MutexGuard::unlock_fair(terminal);
        piece
    };

    if copying.is_missing() {
        return ScrollbackReady::NoOutput;
    }

    let folder = match folder_from(env::var_os("XDG_RUNTIME_DIR"), env::var_os("FLATPAK_ID")) {
        Ok(folder) => folder,
        Err(error) => return ScrollbackReady::Failed(error),
    };
    let name = match random_name(process::id()) {
        Ok(name) => name,
        Err(error) => return ScrollbackReady::Failed(error),
    };

    let (mut file, path) = match create_new_in(&folder, &name) {
        Ok(created) => created,
        Err(error) => return ScrollbackReady::Failed(error),
    };
    let kept = TempFile::new(path.clone());

    if let Err(error) = write_piece(&mut file, &path, &first) {
        return ScrollbackReady::Failed(error);
    }

    let mut is_more = first.is_more;

    while is_more {
        let piece = {
            let terminal = shell.terminal();
            let piece = terminal.copy_a_piece(&mut copying);

            MutexGuard::unlock_fair(terminal);
            piece
        };

        if copying.is_missing() {
            return ScrollbackReady::NoOutput;
        }

        if let Err(error) = write_piece(&mut file, &path, &piece) {
            return ScrollbackReady::Failed(error);
        }

        is_more = piece.is_more;
    }

    if let Err(source) = file.flush() {
        return ScrollbackReady::Failed(ScrollbackError::WriteFile { path, source });
    }

    ScrollbackReady::Ready {
        file: kept,
        line: copying.top_line(),
    }
}

fn write_piece(
    file: &mut File,
    path: &Path,
    piece: &vibeterm_vt::Piece,
) -> Result<(), ScrollbackError> {
    let fail = |source| ScrollbackError::WriteFile {
        path: path.to_path_buf(),
        source,
    };

    if piece.restarted {
        file.set_len(0).map_err(fail)?;
        file.seek(SeekFrom::Start(0)).map_err(fail)?;
    }

    if !piece.text.is_empty() {
        file.write_all(piece.text.as_bytes()).map_err(fail)?;
    }

    Ok(())
}

fn folder_from(
    runtime_dir: Option<OsString>,
    flatpak_id: Option<OsString>,
) -> Result<PathBuf, ScrollbackError> {
    let base = runtime_dir
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or(ScrollbackError::NoRuntimeDir)?;

    match flatpak_id.filter(|id| !id.is_empty() && Path::new(FLATPAK_MARK).exists()) {
        Some(id) => Ok(base.join("app").join(id).join(FLATPAK_FOLDER)),
        None => Ok(base.join(FOLDER)),
    }
}

#[derive(Debug)]
pub(crate) enum DirRefusal {
    NotOwned,
    OpenToOthers { mode: u32 },
    Io(io::Error),
}

pub(crate) fn open_owned_dir(folder: &Path) -> Result<(OwnedFd, u32), DirRefusal> {
    let dir = open(
        folder,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|error| DirRefusal::Io(error.into()))?;
    let stat = fstat(&dir).map_err(|error| DirRefusal::Io(error.into()))?;

    if Uid::from_raw(stat.st_uid) != getuid() {
        return Err(DirRefusal::NotOwned);
    }

    Ok((dir, stat.st_mode & 0o777))
}

pub(crate) fn open_closed_dir(folder: &Path) -> Result<OwnedFd, DirRefusal> {
    let (dir, mode) = open_owned_dir(folder)?;

    if mode & 0o077 != 0 {
        return Err(DirRefusal::OpenToOthers { mode });
    }

    Ok(dir)
}

fn open_private_dir(folder: &Path) -> Result<OwnedFd, ScrollbackError> {
    let prepare = |source| ScrollbackError::PrepareDir {
        path: folder.to_path_buf(),
        source,
    };

    if let Err(error) = DirBuilder::new().mode(0o700).create(folder)
        && error.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(prepare(error));
    }

    let (dir, mode) = match open_owned_dir(folder) {
        Ok(opened) => opened,

        Err(DirRefusal::NotOwned) => {
            return Err(ScrollbackError::NotOwned {
                path: folder.to_path_buf(),
            });
        }

        Err(DirRefusal::OpenToOthers { .. }) => unreachable!(),
        Err(DirRefusal::Io(source)) => return Err(prepare(source)),
    };

    if mode != 0o700 {
        fchmod(&dir, Mode::from_raw_mode(0o700)).map_err(|error| prepare(error.into()))?;
    }

    Ok(dir)
}

fn create_new_in(folder: &Path, name: &str) -> Result<(File, PathBuf), ScrollbackError> {
    let dir = open_private_dir(folder)?;
    let path = folder.join(name);
    let fail = |source| ScrollbackError::CreateFile {
        path: path.clone(),
        source,
    };
    let mode = Mode::RUSR | Mode::WUSR;

    let fd = openat(
        &dir,
        name,
        OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        mode,
    )
    .map_err(|error| fail(error.into()))?;

    fchmod(&fd, mode).map_err(|error| fail(error.into()))?;
    Ok((File::from(fd), path))
}

fn random_name(pid: u32) -> Result<String, ScrollbackError> {
    let mut bytes = [0u8; RANDOM_BYTES];
    let mut source =
        File::open("/dev/urandom").map_err(|source| ScrollbackError::Random { source })?;

    source
        .read_exact(&mut bytes)
        .map_err(|source| ScrollbackError::Random { source })?;

    let mut hex = String::with_capacity(RANDOM_BYTES * 2);

    for byte in bytes {
        use std::fmt::Write as _;

        let _ = write!(&mut hex, "{byte:02x}");
    }

    Ok(format!("{pid}-{hex}.txt"))
}

fn remove_leftovers_in(folder: &Path, is_running: impl Fn(u32) -> bool) {
    let Ok((dir, _)) = open_owned_dir(folder) else {
        return;
    };

    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };

    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(pid) = name
            .to_str()
            .and_then(|text| text.strip_suffix(".txt"))
            .and_then(|text| text.split_once('-'))
            .and_then(|(pid, _)| pid.parse::<u32>().ok())
        else {
            continue;
        };

        if !is_running(pid) {
            let _ = unlinkat(&dir, &name, AtFlags::empty());
        }
    }
}

fn is_pid_alive(pid: u32) -> bool {
    if pid == process::id() {
        return true;
    }

    let Ok(raw) = i32::try_from(pid) else {
        return false;
    };
    let Some(pid) = Pid::from_raw(raw) else {
        return false;
    };

    test_kill_process(pid) != Err(Errno::SRCH)
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        os::unix::fs::{PermissionsExt, symlink},
        path::PathBuf,
        process,
    };

    use super::{
        ScrollbackError, ScrollbackReady, TempFile, create_new_in, folder_from, remove_leftovers_in,
    };

    fn scratch(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("vibeterm-scrollback-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&dir);

        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_scrollback_folder_is_0700_and_the_file_is_0600() {
        let base = scratch("modes");
        let folder = base.join("vibeterm-scrollback");

        let (file, path) = create_new_in(&folder, "1-abcdef.txt").unwrap();

        drop(file);

        let folder_mode = fs::metadata(&folder).unwrap().permissions().mode() & 0o777;
        let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;

        assert_eq!(folder_mode, 0o700);
        assert_eq!(file_mode, 0o600);

        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_symlink_planted_where_the_file_would_go_is_refused() {
        let base = scratch("symlink");
        let folder = base.join("vibeterm-scrollback");
        let target = base.join("victim.txt");

        fs::create_dir_all(&folder).unwrap();
        fs::write(&target, "untouched").unwrap();
        symlink(&target, folder.join("planted.txt")).unwrap();
        symlink(base.join("nowhere"), folder.join("dangling.txt")).unwrap();

        assert!(matches!(
            create_new_in(&folder, "planted.txt"),
            Err(ScrollbackError::CreateFile { .. })
        ));
        assert!(matches!(
            create_new_in(&folder, "dangling.txt"),
            Err(ScrollbackError::CreateFile { .. })
        ));
        assert_eq!(fs::read_to_string(&target).unwrap(), "untouched");

        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_file_no_window_took_goes_with_its_news() {
        let base = scratch("untaken");
        let folder = base.join("vibeterm-scrollback");

        let (file, path) = create_new_in(&folder, "1-abcdef.txt").unwrap();

        drop(file);

        let news = ScrollbackReady::Ready {
            file: TempFile::new(path.clone()),
            line: None,
        };

        assert!(path.exists());

        drop(news);

        assert!(!path.exists());

        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn without_a_runtime_folder_writing_is_refused() {
        assert!(matches!(
            folder_from(None, None),
            Err(ScrollbackError::NoRuntimeDir)
        ));
        assert!(matches!(
            folder_from(Some("relative/path".into()), None),
            Err(ScrollbackError::NoRuntimeDir)
        ));
    }

    #[test]
    fn leftovers_from_dead_processes_are_removed_while_a_running_ones_stays() {
        let base = scratch("leftovers");
        let folder = base.join("vibeterm-scrollback");

        let (dead_file, dead_path) = create_new_in(&folder, "999999-deadbeef.txt").unwrap();
        let (live_file, live_path) = create_new_in(&folder, "42-cafebabe.txt").unwrap();

        drop(dead_file);
        drop(live_file);

        remove_leftovers_in(&folder, |pid| pid == 42);

        assert!(!dead_path.exists());
        assert!(live_path.exists());

        fs::remove_dir_all(&base).unwrap();
    }
}
