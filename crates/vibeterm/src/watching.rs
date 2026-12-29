use std::{
    collections::BTreeSet,
    fs, io,
    mem::MaybeUninit,
    path::{Path, PathBuf},
    time::Duration,
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::inotify,
    io::Errno,
};

use crate::{crew, loaded::Loaded, places::Places};

const SETTLES_IN: Duration = Duration::from_millis(40);
const BUFFER: usize = 4096;

pub fn tell_of_changes(places: Places, tell: impl Fn(&Loaded) + Send + 'static) {
    crew::set_to(move || {
        if let Err(error) = watch(&places, &tell) {
            tracing::warn!(
                error = &error as &dyn std::error::Error,
                "changes to the settings will not be seen"
            );
        }
    });
}

fn watch(places: &Places, tell: &impl Fn(&Loaded)) -> io::Result<()> {
    let watching = inotify::init(inotify::CreateFlags::CLOEXEC | inotify::CreateFlags::NONBLOCK)?;
    let mut buffer = [MaybeUninit::uninit(); BUFFER];
    let mut before = Loaded::from(places);

    loop {
        for folder in folders(places) {
            let wanted = inotify::WatchFlags::CLOSE_WRITE
                | inotify::WatchFlags::MOVED_TO
                | inotify::WatchFlags::MOVED_FROM
                | inotify::WatchFlags::DELETE
                | inotify::WatchFlags::CREATE;

            match inotify::add_watch(&watching, &folder, wanted) {
                Ok(_) | Err(Errno::NOENT) => {}
                Err(error) => return Err(error.into()),
            }
        }

        wait_for_a_change(&watching, None)?;

        loop {
            let mut reader = inotify::Reader::new(&watching, &mut buffer);

            while reader.next().is_ok() {}

            if !wait_for_a_change(&watching, Some(SETTLES_IN))? {
                break;
            }
        }

        let loaded = Loaded::from(places);

        if loaded != before {
            before.clone_from(&loaded);
            tell(&loaded);
        }
    }
}

fn wait_for_a_change(
    watching: &rustix::fd::OwnedFd,
    longest: Option<Duration>,
) -> io::Result<bool> {
    let longest = longest.map(|longest| Timespec {
        tv_sec: longest.as_secs() as i64,
        tv_nsec: longest.subsec_nanos().into(),
    });

    loop {
        match poll(
            &mut [PollFd::new(watching, PollFlags::IN)],
            longest.as_ref(),
        ) {
            Ok(ready) => return Ok(ready > 0),
            Err(Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
}

fn folders(places: &Places) -> BTreeSet<PathBuf> {
    let real = places.config.canonicalize().ok();
    let themes = fs::read_dir(&places.themes)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|theme| theme.path().canonicalize().ok());

    let files = [Some(places.config.clone()), real]
        .into_iter()
        .flatten()
        .chain(themes);
    let mut folders: BTreeSet<PathBuf> = files
        .filter_map(|file| file.parent().map(PathBuf::from))
        .map(|folder| {
            if folder.as_os_str().is_empty() {
                PathBuf::from(".")
            } else {
                folder
            }
        })
        .collect();

    folders.insert(places.themes.clone());
    folders.extend(places.themes.parent().map(PathBuf::from));
    folders
        .iter()
        .map(|folder| nearest_there_is(folder))
        .collect()
}

fn nearest_there_is(folder: &Path) -> PathBuf {
    folder
        .ancestors()
        .find(|folder| folder.is_dir())
        .unwrap_or(folder)
        .to_path_buf()
}
