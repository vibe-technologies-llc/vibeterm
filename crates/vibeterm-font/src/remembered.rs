use std::{
    collections::{HashMap, HashSet, VecDeque},
    ffi::OsStr,
    fs,
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    process,
    time::{Duration, SystemTime},
};

use crate::fonts::Installed;

const KIND: &[u8] = b"vibeterm fonts 2\n";
const FOR_ITS_OWNER_ALONE: u32 = 0o600;
const EXTENSIONS: [&str; 4] = ["ttf", "otf", "ttc", "otc"];
const DEEPEST_FOLDER: usize = 12;
const SETTLES_IN: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    size: u64,
    seconds: i64,
    nanoseconds: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub path: PathBuf,
    pub stamp: Stamp,
    pub faces: Vec<Installed>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    path: PathBuf,
    stamp: Option<Stamp>,
    folders: Vec<PathBuf>,
    pub files: Vec<Known>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Remembered(HashMap<PathBuf, Folder>);

pub struct Found {
    pub folders: Vec<Folder>,
    pub is_news: bool,
}

struct Read {
    folder: Folder,
    unread: Vec<(PathBuf, Stamp)>,
}

struct Reading<'a>(&'a [u8]);

impl Stamp {
    fn of(said: &fs::Metadata) -> Self {
        Self {
            size: said.size(),
            seconds: said.mtime(),
            nanoseconds: said.mtime_nsec(),
        }
    }
}

impl Remembered {
    pub fn read(file: &Path) -> Self {
        fs::read(file)
            .ok()
            .and_then(|bytes| Self::understood(&bytes))
            .unwrap_or_default()
    }

    pub fn found_again(
        mut self,
        folders: &[PathBuf],
        names_in: impl FnOnce(&[PathBuf]) -> Vec<Vec<Installed>>,
    ) -> Found {
        let mut found: Vec<Folder> = Vec::new();
        let mut unread: Vec<(usize, Stamp)> = Vec::new();
        let mut paths: Vec<PathBuf> = Vec::new();
        let mut seen = HashSet::new();
        let mut is_news = false;
        let mut waiting: VecDeque<(PathBuf, usize)> =
            folders.iter().map(|folder| (folder.clone(), 0)).collect();

        while let Some((path, depth)) = waiting.pop_front() {
            let Ok(said) = fs::metadata(&path) else {
                continue;
            };

            if depth > DEEPEST_FOLDER || !said.is_dir() || !seen.insert((said.dev(), said.ino())) {
                continue;
            }

            let stamp = Stamp::of(&said);
            let before = self.0.remove(&path);

            let folder = match before {
                Some(before) if before.stamp == Some(stamp) => before,

                before => {
                    let has_settled = said
                        .modified()
                        .is_ok_and(|changed| changed + SETTLES_IN < SystemTime::now());
                    let read = Folder::read(path, has_settled.then_some(stamp), before);

                    unread.extend(read.unread.iter().map(|(_, stamp)| (found.len(), *stamp)));
                    paths.extend(read.unread.into_iter().map(|(path, _)| path));
                    is_news = true;
                    read.folder
                }
            };

            waiting.extend(folder.folders.iter().cloned().map(|path| (path, depth + 1)));
            found.push(folder);
        }

        let names = names_in(&paths);

        for ((path, (folder, stamp)), faces) in paths.into_iter().zip(unread).zip(names) {
            found[folder].files.push(Known { path, stamp, faces });
        }

        Found {
            folders: found,
            is_news: is_news || !self.0.is_empty(),
        }
    }

    fn understood(bytes: &[u8]) -> Option<Self> {
        let mut reading = Reading(bytes.strip_prefix(KIND)?);
        let mut folders = HashMap::new();

        while !reading.0.is_empty() {
            let folder = reading.folder()?;

            folders.insert(folder.path.clone(), folder);
        }

        Some(Self(folders))
    }
}

impl Folder {
    fn read(path: PathBuf, stamp: Option<Stamp>, before: Option<Self>) -> Read {
        let mut known: HashMap<PathBuf, Known> = before
            .into_iter()
            .flat_map(|before| before.files)
            .map(|known| (known.path.clone(), known))
            .collect();
        let mut folder = Self {
            path,
            stamp,
            folders: Vec::new(),
            files: Vec::new(),
        };
        let mut unread = Vec::new();

        for entry in fs::read_dir(&folder.path).into_iter().flatten().flatten() {
            let path = entry.path();

            if is_a_font(&path) {
                let Ok(stamp) = fs::metadata(&path).map(|said| Stamp::of(&said)) else {
                    continue;
                };

                match known.remove(&path).filter(|known| known.stamp == stamp) {
                    Some(known) => folder.files.push(known),
                    None => unread.push((path, stamp)),
                }
            } else if entry
                .file_type()
                .is_ok_and(|kind| kind.is_dir() || kind.is_symlink() && path.is_dir())
            {
                folder.folders.push(path);
            }
        }

        Read { folder, unread }
    }
}

pub fn remember(folders: &[Folder], file: &Path) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }

    let beside = file.with_extension(process::id().to_string());
    let written = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(FOR_ITS_OWNER_ALONE)
        .open(&beside)
        .and_then(|mut to| to.write_all(&written(folders)))
        .and_then(|()| fs::rename(&beside, file));

    if written.is_err() {
        let _ = fs::remove_file(&beside);
    }

    written
}

fn is_a_font(path: &Path) -> bool {
    path.extension().is_some_and(|extension| {
        EXTENSIONS
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

fn written(folders: &[Folder]) -> Vec<u8> {
    let mut bytes = KIND.to_vec();

    for Folder {
        path,
        stamp,
        folders,
        files,
    } in folders
    {
        write_text(path.as_os_str().as_bytes(), &mut bytes);
        write_number(stamp.is_some().into(), &mut bytes);

        if let Some(stamp) = stamp {
            write_stamp(*stamp, &mut bytes);
        }

        write_number(folders.len() as u64, &mut bytes);

        for folder in folders {
            write_text(folder.as_os_str().as_bytes(), &mut bytes);
        }

        write_number(files.len() as u64, &mut bytes);

        for file in files {
            write_file(file, &mut bytes);
        }
    }

    bytes
}

fn write_file(Known { path, stamp, faces }: &Known, to: &mut Vec<u8>) {
    write_text(path.as_os_str().as_bytes(), to);
    write_stamp(*stamp, to);
    write_number(faces.len() as u64, to);

    for face in faces {
        for number in [
            face.index as u64,
            face.weight.into(),
            face.is_slanted.into(),
            face.is_monospaced.into(),
            face.families.len() as u64,
        ] {
            write_number(number, to);
        }

        for family in &face.families {
            write_text(family.as_bytes(), to);
        }
    }
}

fn write_stamp(stamp: Stamp, to: &mut Vec<u8>) {
    for number in [
        stamp.size,
        stamp.seconds.cast_unsigned(),
        stamp.nanoseconds.cast_unsigned(),
    ] {
        write_number(number, to);
    }
}

fn write_number(number: u64, to: &mut Vec<u8>) {
    to.extend_from_slice(&number.to_le_bytes());
}

fn write_text(text: &[u8], to: &mut Vec<u8>) {
    write_number(text.len() as u64, to);
    to.extend_from_slice(text);
}

impl<'a> Reading<'a> {
    fn number(&mut self) -> Option<u64> {
        let (number, rest) = self.0.split_first_chunk()?;

        self.0 = rest;
        Some(u64::from_le_bytes(*number))
    }

    fn text(&mut self) -> Option<&'a [u8]> {
        let length = usize::try_from(self.number()?).ok()?;
        let (text, rest) = self.0.split_at_checked(length)?;

        self.0 = rest;
        Some(text)
    }

    fn path(&mut self) -> Option<PathBuf> {
        self.text().map(OsStr::from_bytes).map(PathBuf::from)
    }

    fn each<T>(&mut self, mut read: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        (0..self.number()?).map(|_| read(self)).collect()
    }

    fn stamp(&mut self) -> Option<Stamp> {
        Some(Stamp {
            size: self.number()?,
            seconds: self.number()?.cast_signed(),
            nanoseconds: self.number()?.cast_signed(),
        })
    }

    fn folder(&mut self) -> Option<Folder> {
        Some(Folder {
            path: self.path()?,
            stamp: if self.number()? == 0 {
                None
            } else {
                Some(self.stamp()?)
            },
            folders: self.each(Self::path)?,
            files: self.each(Self::file)?,
        })
    }

    fn file(&mut self) -> Option<Known> {
        let path = self.path()?;

        Some(Known {
            stamp: self.stamp()?,
            faces: self.each(|reading| reading.face(&path))?,
            path,
        })
    }

    fn face(&mut self, path: &Path) -> Option<Installed> {
        Some(Installed {
            path: path.to_path_buf(),
            index: usize::try_from(self.number()?).ok()?,
            weight: u16::try_from(self.number()?).ok()?,
            is_slanted: self.number()? != 0,
            is_monospaced: self.number()? != 0,
            families: self.each(|reading| String::from_utf8(reading.text()?.to_vec()).ok())?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        fs::{self, File},
        path::{Path, PathBuf},
        process,
        time::{Duration, SystemTime},
    };

    use super::{Folder, Found, Known, Remembered, Stamp, remember, written};
    use crate::fonts::Installed;

    fn named(path: &Path) -> Installed {
        Installed {
            path: path.to_path_buf(),
            index: 3,
            families: vec!["Ä Font".to_owned(), "Another".to_owned()],
            weight: 700,
            is_slanted: true,
            is_monospaced: false,
        }
    }

    fn known(path: &str) -> Folder {
        let path = PathBuf::from(path);
        let stamp = Stamp {
            size: 9,
            seconds: -4,
            nanoseconds: 7,
        };

        Folder {
            path: PathBuf::from("/a"),
            stamp: Some(stamp),
            folders: vec![PathBuf::from("/a/b\n")],
            files: vec![Known {
                stamp,
                faces: vec![named(&path)],
                path,
            }],
        }
    }

    fn made(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("vibeterm-{name}-{}", process::id()));

        fs::create_dir_all(folder.join("deeper")).unwrap();
        folder
    }

    fn age(path: &Path) {
        let long_ago = SystemTime::now() - Duration::from_secs(60);

        File::open(path).unwrap().set_modified(long_ago).unwrap();
    }

    fn found(remembered: Remembered, folder: &Path) -> (Found, Vec<PathBuf>) {
        let mut read = Vec::new();

        let found = remembered.found_again(&[folder.to_path_buf()], |paths| {
            read = paths.to_vec();
            paths.iter().map(|path| vec![named(path)]).collect()
        });

        (found, read)
    }

    fn remembering(found: &Found) -> Remembered {
        Remembered::understood(&written(&found.folders)).unwrap()
    }

    #[test]
    fn what_is_remembered_is_read_as_it_was_written() {
        let folder = made("fonts");
        let file = folder.join("deepest").join("fonts");
        let known = known("/a/two\n.ttf");

        remember(std::slice::from_ref(&known), &file).unwrap();

        let read = Remembered::read(&file);

        fs::remove_dir_all(folder).unwrap();

        assert_eq!(read.0.into_values().collect::<Vec<_>>(), [known]);
    }

    #[test]
    fn only_what_is_new_in_a_folder_that_changed_is_read() {
        let folder = made("changing");
        let deeper = folder.join("deeper");
        let one = folder.join("one.ttf");
        let two = deeper.join("two.OTF");
        let three = deeper.join("three.ttf");

        fs::write(&one, "one").unwrap();
        fs::write(&two, "two").unwrap();
        fs::write(folder.join("no font.txt"), "").unwrap();
        age(&folder);
        age(&deeper);

        let (first, read) = found(Remembered::default(), &folder);

        assert!(first.is_news);
        assert_eq!(read, [one.clone(), two.clone()]);

        let (again, read) = found(remembering(&first), &folder);

        assert!(!again.is_news);
        assert!(read.is_empty());
        assert_eq!(again.folders, first.folders);

        fs::write(&three, "three").unwrap();

        let (added, read) = found(remembering(&again), &folder);

        assert!(added.is_news);
        assert_eq!(read, [three]);
        assert_eq!(added.folders[1].files.len(), 2);

        let (unsettled, _) = found(remembering(&added), &folder);

        assert!(unsettled.is_news);

        fs::remove_dir_all(&deeper).unwrap();
        age(&folder);

        let (left, read) = found(remembering(&unsettled), &folder);

        fs::remove_dir_all(&folder).unwrap();

        assert!(left.is_news);
        assert!(read.is_empty());
        assert_eq!(left.folders.len(), 1);
        assert_eq!(left.folders[0].files[0].path, one);
    }

    #[test]
    fn a_file_cut_short_or_of_another_kind_is_as_good_as_none() {
        let whole = written(&[known("/a/one.ttf")]);

        for length in 0..whole.len() {
            let read = Remembered::understood(&whole[..length]);

            assert!(read.is_none_or(|read| read.0.is_empty()), "{length}");
        }

        assert_eq!(Remembered::understood(b"vibeterm fonts 1\n"), None);
    }
}
