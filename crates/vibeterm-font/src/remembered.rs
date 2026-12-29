use std::{
    collections::HashMap,
    ffi::OsStr,
    fs,
    io::{self, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    process,
};

use crate::fonts::Installed;

const KIND: &[u8] = b"vibeterm fonts 1\n";
const FOR_ITS_OWNER_ALONE: u32 = 0o600;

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

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Remembered(HashMap<PathBuf, Known>);

struct Reading<'a>(&'a [u8]);

impl Stamp {
    pub fn of(path: &Path) -> Option<Self> {
        let said = fs::metadata(path).ok()?;

        Some(Self {
            size: said.size(),
            seconds: said.mtime(),
            nanoseconds: said.mtime_nsec(),
        })
    }
}

impl Remembered {
    pub fn read(file: &Path) -> Self {
        fs::read(file)
            .ok()
            .and_then(|bytes| Self::understood(&bytes))
            .unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn faces_of(&self, path: &Path, stamp: Stamp) -> Option<&Known> {
        self.0.get(path).filter(|known| known.stamp == stamp)
    }

    fn understood(bytes: &[u8]) -> Option<Self> {
        let mut reading = Reading(bytes.strip_prefix(KIND)?);
        let mut known = HashMap::new();

        while !reading.0.is_empty() {
            let path = reading.path()?;
            let stamp = Stamp {
                size: reading.number()?,
                seconds: reading.number()?.cast_signed(),
                nanoseconds: reading.number()?.cast_signed(),
            };
            let faces = (0..reading.number()?)
                .map(|_| reading.face(&path))
                .collect::<Option<Vec<Installed>>>()?;

            known.insert(path.clone(), Known { path, stamp, faces });
        }

        Some(Self(known))
    }
}

pub fn remember(known: &[Known], file: &Path) -> io::Result<()> {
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
        .and_then(|mut to| to.write_all(&written(known)))
        .and_then(|()| fs::rename(&beside, file));

    if written.is_err() {
        let _ = fs::remove_file(&beside);
    }

    written
}

fn written(known: &[Known]) -> Vec<u8> {
    let mut bytes = KIND.to_vec();

    for Known { path, stamp, faces } in known {
        write_text(path.as_os_str().as_bytes(), &mut bytes);

        for number in [
            stamp.size,
            stamp.seconds.cast_unsigned(),
            stamp.nanoseconds.cast_unsigned(),
            faces.len() as u64,
        ] {
            write_number(number, &mut bytes);
        }

        for face in faces {
            for number in [
                face.index as u64,
                face.weight.into(),
                face.is_slanted.into(),
                face.is_monospaced.into(),
                face.families.len() as u64,
            ] {
                write_number(number, &mut bytes);
            }

            for family in &face.families {
                write_text(family.as_bytes(), &mut bytes);
            }
        }
    }

    bytes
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

    fn face(&mut self, path: &Path) -> Option<Installed> {
        Some(Installed {
            path: path.to_path_buf(),
            index: usize::try_from(self.number()?).ok()?,
            weight: u16::try_from(self.number()?).ok()?,
            is_slanted: self.number()? != 0,
            is_monospaced: self.number()? != 0,
            families: (0..self.number()?)
                .map(|_| String::from_utf8(self.text()?.to_vec()).ok())
                .collect::<Option<Vec<String>>>()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{env, fs, path::PathBuf, process};

    use super::{Known, Remembered, Stamp, remember, written};
    use crate::fonts::Installed;

    fn known(path: &str) -> Known {
        let path = PathBuf::from(path);

        Known {
            stamp: Stamp {
                size: 9,
                seconds: -4,
                nanoseconds: 7,
            },
            faces: vec![Installed {
                path: path.clone(),
                index: 3,
                families: vec!["Ä Font".to_owned(), "Another".to_owned()],
                weight: 700,
                is_slanted: true,
                is_monospaced: false,
            }],
            path,
        }
    }

    #[test]
    fn what_is_remembered_is_read_as_it_was_written() {
        let folder = env::temp_dir().join(format!("vibeterm-fonts-{}", process::id()));
        let file = folder.join("deeper").join("fonts");
        let known = [known("/a/one.ttf"), known("/a/two\n.ttf")];

        remember(&known, &file).unwrap();

        let read = Remembered::read(&file);

        fs::remove_dir_all(folder).unwrap();

        assert_eq!(read.len(), 2);

        for known in &known {
            assert_eq!(read.faces_of(&known.path, known.stamp), Some(known));
        }
    }

    #[test]
    fn a_font_changed_since_is_not_remembered() {
        let known = known("/a/one.ttf");
        let read = Remembered::understood(&written(std::slice::from_ref(&known))).unwrap();
        let later = Stamp {
            nanoseconds: 8,
            ..known.stamp
        };

        assert_eq!(read.faces_of(&known.path, later), None);
    }

    #[test]
    fn a_file_cut_short_or_of_another_kind_is_as_good_as_none() {
        let whole = written(&[known("/a/one.ttf")]);

        for length in 0..whole.len() {
            let read = Remembered::understood(&whole[..length]);

            assert!(read.is_none_or(|read| read.len() == 0), "{length}");
        }

        assert_eq!(Remembered::understood(b"vibeterm fonts 2\n"), None);
    }
}
