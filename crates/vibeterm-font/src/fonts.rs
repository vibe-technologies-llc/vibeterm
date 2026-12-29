use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock, Weak,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use parking_lot::Mutex;
use swash::{Attributes, FontRef, StringId, Style, Weight};

use crate::{
    Error, Face, Hinting, Manner, Result,
    preferences::Preferences,
    remembered::{Known, Remembered, Stamp, remember},
    sfnt::tables_alone,
};

const EXTENSIONS: [&str; 4] = ["ttf", "otf", "ttc", "otc"];
const NAMING: [&[u8; 4]; 4] = [b"name", b"OS/2", b"post", b"head"];
const MAPPING: [&[u8; 4]; 2] = [b"cmap", b"head"];
const COLOURED: [&[u8; 4]; 3] = [b"CBDT", b"COLR", b"sbix"];
const A_LETTER: u32 = 'M' as u32;
const DEEPEST_FOLDER: usize = 12;
const MOST_READERS: usize = 8;
const BATCH: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Installed {
    pub path: PathBuf,
    pub index: usize,
    pub families: Vec<String>,
    pub weight: u16,
    pub is_slanted: bool,
    pub is_monospaced: bool,
}

#[derive(Debug, Default)]
struct Coverage {
    ranges: Vec<(u32, u32)>,
    is_coloured: bool,
}

#[derive(Debug, Default)]
pub struct Fonts {
    preferences: Preferences,
    installed: Vec<Installed>,
    coverage: OnceLock<Vec<Coverage>>,
    read: Mutex<HashMap<(usize, Manner), Arc<Face>>>,
    typefaces: Mutex<HashMap<String, Weak<Faces>>>,
}

impl Fonts {
    pub fn installed() -> Self {
        let preferences = Preferences::of_the_desktop();
        let files = font_files(&preferences.folders);
        let faces = in_parallel(&files, |path| read_names(path));

        Self::with(preferences, faces)
    }

    pub fn installed_or_remembered(file: &Path) -> Self {
        let preferences = Preferences::of_the_desktop();
        let files = font_files(&preferences.folders);
        let remembered = Remembered::read(file);

        let known: Vec<(Known, bool)> = in_parallel(&files, |path| known(path, &remembered))
            .into_iter()
            .flatten()
            .collect();

        let is_news = known.len() != remembered.len() || known.iter().any(|(_, is_new)| *is_new);
        let known: Vec<Known> = known.into_iter().map(|(known, _)| known).collect();

        if is_news {
            let _ = remember(&known, file);
        }

        Self::with(
            preferences,
            known.into_iter().map(|known| known.faces).collect(),
        )
    }

    fn with(preferences: Preferences, faces: Vec<Vec<Installed>>) -> Self {
        let mut installed: Vec<Installed> = faces.into_iter().flatten().collect();

        installed.sort_by(|one, other| (&one.path, one.index).cmp(&(&other.path, other.index)));

        Self {
            preferences,
            installed,
            coverage: OnceLock::new(),
            read: Mutex::default(),
            typefaces: Mutex::default(),
        }
    }

    pub fn hinting(&self) -> Hinting {
        self.preferences.hinting
    }

    pub fn family(&self, family: &str) -> Result<Typeface> {
        self.typeface(family).ok_or_else(|| Error::FamilyMissing {
            family: family.to_owned(),
        })?
    }

    pub fn interface(&self) -> Option<Typeface> {
        const FIRST: [&str; 2] = ["Inter", "Inter Variable"];

        FIRST
            .into_iter()
            .chain(self.preferences.proportional.iter().map(String::as_str))
            .find_map(|family| self.typeface(family)?.ok())
    }

    pub fn monospace(&self) -> Result<Typeface> {
        for family in &self.preferences.monospace {
            if self.writes_letters(family)
                && let Some(found) = self.typeface(family)
            {
                return found;
            }
        }

        self.installed
            .iter()
            .filter(|face| face.is_monospaced)
            .filter_map(|face| face.families.first())
            .find(|family| self.writes_letters(family))
            .and_then(|family| self.typeface(family))
            .ok_or(Error::NoMonospace)?
    }

    pub fn monospace_families(&self) -> Vec<&str> {
        let mut families: Vec<&str> = self
            .installed
            .iter()
            .filter(|face| face.is_monospaced)
            .filter_map(|face| face.families.first())
            .map(String::as_str)
            .filter(|family| !family.contains("Emoji") && !family.contains("CJK"))
            .collect();

        families.sort_unstable();
        families.dedup();
        families
    }

    pub fn families(&self) -> Vec<&str> {
        let mut families: Vec<&str> = self
            .installed
            .iter()
            .filter_map(|face| face.families.first())
            .map(String::as_str)
            .filter(|family| !family.contains("Emoji"))
            .collect();

        families.sort_unstable();
        families.dedup();
        families
    }

    pub fn covering(&self, letters: &str, manner: Manner, is_wide: bool) -> Option<Arc<Face>> {
        let coverage = self.coverage.get_or_init(|| self.read_coverage());
        let wants_colour = letters.contains('\u{fe0f}') || letters.chars().any(is_an_emoji);
        let wanted: Vec<u32> = letters
            .chars()
            .filter(|letter| !joins_silently(*letter))
            .map(u32::from)
            .collect();
        let first = wanted.first()?;

        let (place, face, _) = self
            .installed
            .iter()
            .zip(coverage)
            .enumerate()
            .map(|(place, (face, coverage))| (place, face, coverage))
            .filter(|(.., coverage)| coverage.has(*first))
            .min_by_key(|(_, face, coverage)| {
                let missing = wanted
                    .iter()
                    .filter(|letter| !coverage.has(**letter))
                    .count();

                (
                    coverage.is_coloured != wants_colour,
                    missing,
                    !is_wide && face.is_wide(),
                    self.rank(face, wants_colour),
                    face.distance(manner),
                )
            })?;

        if let Some(face) = self.read.lock().get(&(place, manner)) {
            return Some(Arc::clone(face));
        }

        let face = Arc::new(Face::read(face, manner).ok()?);

        self.read.lock().insert((place, manner), Arc::clone(&face));
        Some(face)
    }

    pub fn learn_what_each_covers(&self) {
        self.coverage.get_or_init(|| self.read_coverage());
    }

    fn rank(&self, face: &Installed, wants_colour: bool) -> usize {
        let place = |families: &[String]| {
            families
                .iter()
                .position(|family| face.families.contains(family))
        };
        let lists = if wants_colour {
            [&self.preferences.emoji, &self.preferences.monospace]
        } else {
            [&self.preferences.monospace, &self.preferences.proportional]
        };
        let listed = lists.iter().map(|list| list.len()).sum::<usize>();
        let is_symbols = || {
            face.families
                .iter()
                .any(|family| family.starts_with("Symbols Nerd Font"))
        };

        if let Some(place) = place(lists[0]) {
            place
        } else if let Some(place) = place(lists[1]) {
            lists[0].len() + place
        } else if is_symbols() {
            listed
        } else if face.is_monospaced {
            listed + 1
        } else {
            listed + 2
        }
    }

    fn typeface(&self, family: &str) -> Option<Result<Typeface>> {
        let wanted = spelled(family);
        let nearest = |manner: Manner| {
            self.installed
                .iter()
                .filter(|face| face.families.iter().any(|named| spelled(named) == wanted))
                .min_by_key(|face| face.distance(manner))
        };
        let plain = nearest(Manner::Plain)?;
        let family = plain.families.first()?.clone();

        let mut typefaces = self.typefaces.lock();

        if let Some(faces) = typefaces.get(&wanted).and_then(Weak::upgrade) {
            return Some(Ok(Typeface { family, faces }));
        }

        let read = match Face::read(plain, Manner::Plain) {
            Ok(read) => read,
            Err(error) => return Some(Err(error)),
        };
        let faces = Arc::new(Faces {
            plain: Arc::new(read),
            others: Manner::ALL.map(|manner| Later {
                from: nearest(manner).unwrap_or(plain).clone(),
                read: OnceLock::new(),
            }),
        });

        typefaces.retain(|_, faces| faces.strong_count() > 0);
        typefaces.insert(wanted, Arc::downgrade(&faces));
        Some(Ok(Typeface { family, faces }))
    }

    fn writes_letters(&self, family: &str) -> bool {
        self.installed
            .iter()
            .filter(|face| face.families.iter().any(|named| named == family))
            .min_by_key(|face| face.distance(Manner::Plain))
            .is_some_and(|face| read_coverage(face).has(A_LETTER))
    }

    fn read_coverage(&self) -> Vec<Coverage> {
        in_parallel(&self.installed, read_coverage)
    }
}

#[derive(Debug)]
struct Later {
    from: Installed,
    read: OnceLock<Option<Arc<Face>>>,
}

#[derive(Debug)]
struct Faces {
    plain: Arc<Face>,
    others: [Later; Manner::ALL.len()],
}

#[derive(Clone, Debug)]
pub struct Typeface {
    pub family: String,
    faces: Arc<Faces>,
}

impl Typeface {
    pub fn face(&self, manner: Manner) -> &Arc<Face> {
        let Faces { plain, others } = &*self.faces;

        if manner == Manner::Plain {
            return plain;
        }

        let Later { from, read } = &others[manner as usize];

        read.get_or_init(|| Face::read(from, manner).ok().map(Arc::new))
            .as_ref()
            .unwrap_or(plain)
    }

    pub fn read_every_face(&self) {
        for manner in Manner::ALL {
            self.face(manner);
        }
    }

    pub(crate) fn has(&self, face: &Arc<Face>) -> bool {
        let Faces { plain, others } = &*self.faces;

        others
            .iter()
            .filter_map(|other| other.read.get()?.as_ref())
            .chain([plain])
            .any(|ours| Arc::ptr_eq(ours, face))
    }
}

fn spelled(family: &str) -> String {
    family
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

impl Installed {
    fn is_wide(&self) -> bool {
        self.families.iter().any(|family| family.contains("CJK"))
    }

    fn distance(&self, manner: Manner) -> (bool, u16) {
        let weight = if manner.is_bold() {
            Weight::BOLD
        } else {
            Weight::NORMAL
        };

        (
            self.is_slanted != manner.is_italic(),
            self.weight.abs_diff(weight.0),
        )
    }
}

impl Coverage {
    fn has(&self, letter: u32) -> bool {
        let after = self.ranges.partition_point(|(first, _)| *first <= letter);

        after > 0 && self.ranges[after - 1].1 >= letter
    }
}

fn font_files(folders: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    let mut waiting: VecDeque<(PathBuf, usize)> =
        folders.iter().map(|folder| (folder.clone(), 0)).collect();

    while let Some((folder, depth)) = waiting.pop_front() {
        let is_new = folder
            .canonicalize()
            .is_ok_and(|folder| seen.insert(folder));

        if !is_new || depth > DEEPEST_FOLDER {
            continue;
        }

        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };

        for entry in entries.flatten() {
            let path = entry.path();
            let is_a_font = path.extension().is_some_and(|extension| {
                EXTENSIONS
                    .iter()
                    .any(|known| extension.eq_ignore_ascii_case(known))
            });

            if is_a_font {
                files.push(path);
            } else if entry
                .file_type()
                .is_ok_and(|kind| kind.is_dir() || kind.is_symlink() && path.is_dir())
            {
                waiting.push_back((path, depth + 1));
            }
        }
    }

    files
}

fn known(path: &Path, remembered: &Remembered) -> Option<(Known, bool)> {
    let stamp = Stamp::of(path)?;

    if let Some(known) = remembered.faces_of(path, stamp) {
        return Some((known.clone(), false));
    }

    let known = Known {
        path: path.to_path_buf(),
        stamp,
        faces: read_names(path),
    };

    Some((known, true))
}

fn read_names(path: &Path) -> Vec<Installed> {
    let Ok(faces) = tables_alone(path, &NAMING) else {
        return Vec::new();
    };

    faces
        .iter()
        .enumerate()
        .filter_map(|(index, data)| {
            let font = FontRef::from_index(data, 0)?;
            let attributes = Attributes::from_font(&font);
            let mut families: Vec<String> = Vec::new();

            for id in [StringId::TypographicFamily, StringId::Family] {
                for name in font.localized_strings().filter(|name| name.id() == id) {
                    let name = name.to_string();

                    if name.is_empty() || families.contains(&name) {
                        continue;
                    }

                    families.push(name);
                }
            }

            (!families.is_empty()).then(|| Installed {
                path: path.to_path_buf(),
                index,
                weight: attributes.weight().0,
                is_slanted: attributes.style() != Style::Normal,
                is_monospaced: is_fixed_pitch(&font)
                    || families.iter().any(|family| family.contains(" Mono")),
                families,
            })
        })
        .collect()
}

fn is_fixed_pitch(font: &FontRef<'_>) -> bool {
    const FIXED_PITCH: usize = 12;

    let post = swash::tag_from_bytes(b"post");

    font.table(post)
        .and_then(|table| table.get(FIXED_PITCH..FIXED_PITCH + 4))
        .is_some_and(|said| said != [0; 4])
}

fn read_coverage(face: &Installed) -> Coverage {
    let wanted: Vec<&[u8; 4]> = MAPPING.into_iter().chain(COLOURED).collect();
    let Ok(faces) = tables_alone(&face.path, &wanted[..MAPPING.len()]) else {
        return Coverage::default();
    };
    let Some(font) = faces
        .get(face.index)
        .and_then(|data| FontRef::from_index(data, 0))
    else {
        return Coverage::default();
    };

    let mut letters = Vec::new();

    font.charmap().enumerate(|letter, glyph| {
        if glyph != 0 {
            letters.push(letter);
        }
    });
    letters.sort_unstable();

    let mut ranges: Vec<(u32, u32)> = Vec::new();

    for letter in letters {
        match ranges.last_mut() {
            Some((_, last)) if letter <= *last + 1 => *last = letter,
            _ => ranges.push((letter, letter)),
        }
    }

    Coverage {
        ranges,
        is_coloured: crate::sfnt::has_any(&face.path, face.index, &COLOURED).unwrap_or(false),
    }
}

fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let readers = thread::available_parallelism()
        .map_or(1, NonZeroUsize::get)
        .min(MOST_READERS)
        .min(items.len().div_ceil(BATCH));

    if readers <= 1 {
        return items.iter().map(work).collect();
    }

    let next = AtomicUsize::new(0);
    let take = || {
        let mut done = Vec::new();

        loop {
            let start = next.fetch_add(BATCH, Ordering::Relaxed);

            let Some(rest) = items.get(start..).filter(|rest| !rest.is_empty()) else {
                return done;
            };

            let batch: Vec<R> = rest.iter().take(BATCH).map(&work).collect();

            done.push((start, batch));
        }
    };

    let mut batches: Vec<(usize, Vec<R>)> = thread::scope(|scope| {
        let readers: Vec<_> = (0..readers).map(|_| scope.spawn(take)).collect();

        readers
            .into_iter()
            .filter_map(|reader| reader.join().ok())
            .flatten()
            .collect()
    });

    batches.sort_by_key(|(start, _)| *start);
    batches.into_iter().flat_map(|(_, batch)| batch).collect()
}

fn joins_silently(letter: char) -> bool {
    matches!(letter, '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0020}'..='\u{e007f}')
}

fn is_an_emoji(letter: char) -> bool {
    matches!(
        letter,
        '\u{1f000}'..='\u{1f0ff}'
            | '\u{1f18e}'
            | '\u{1f191}'..='\u{1f19a}'
            | '\u{1f1e6}'..='\u{1f1ff}'
            | '\u{1f200}'..='\u{1f64f}'
            | '\u{1f680}'..='\u{1f6ff}'
            | '\u{1f7e0}'..='\u{1f7eb}'
            | '\u{1f900}'..='\u{1faff}'
            | '⌚' | '⌛' | '⏩'..='⏬' | '⏰' | '⏳' | '◽' | '◾' | '☔' | '☕' | '♈'..='♓'
            | '♿' | '⚓' | '⚡' | '⚪' | '⚫' | '⚽' | '⚾' | '⛄' | '⛅' | '⛎' | '⛔' | '⛪'
            | '⛲' | '⛳' | '⛵' | '⛺' | '⛽' | '✅' | '✊' | '✋' | '✨' | '❌' | '❎'
            | '❓'..='❕' | '❗' | '➕'..='➗' | '➰' | '➿' | '⬛' | '⬜' | '⭐' | '⭕'
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_family_is_known_however_its_words_are_parted() {
        assert_eq!(
            super::spelled("Hack Slash Nerd Font"),
            super::spelled("HackSlash nerd-font")
        );
        assert_ne!(super::spelled("Hack"), super::spelled("Hack Nerd Font"));
    }

    use std::{env, fs, process, sync::Arc};

    use super::Fonts;
    use crate::{Error, Manner};

    fn is_required() -> bool {
        env::var_os("VIBETERM_FONT_TESTS").is_some_and(|said| said == "required")
    }

    #[test]
    fn a_machine_without_fonts_is_told_apart_from_a_family_it_lacks() {
        let none = Fonts::default();

        assert!(matches!(none.monospace(), Err(Error::NoMonospace)));
        assert!(matches!(
            none.family("Iosevka"),
            Err(Error::FamilyMissing { family }) if family == "Iosevka"
        ));
        assert!(none.covering("a", Manner::Plain, false).is_none());
    }

    #[test]
    fn an_emoji_font_is_never_the_monospace_one_though_it_says_it_is() {
        let mut fonts = Fonts::installed();

        fonts
            .installed
            .retain(|face| face.families.contains(&"Noto Color Emoji".to_owned()));

        if fonts.installed.is_empty() {
            assert!(!is_required());

            return;
        }

        for face in &mut fonts.installed {
            face.is_monospaced = true;
        }

        fonts.preferences.monospace = vec!["Noto Color Emoji".to_owned()];

        assert!(matches!(fonts.monospace(), Err(Error::NoMonospace)));
    }

    #[test]
    fn the_first_family_preferred_that_is_installed_is_taken() {
        let mut fonts = Fonts::installed();

        let Ok(any) = fonts.monospace() else {
            assert!(!is_required());

            return;
        };

        fonts.preferences.monospace = vec!["Nowhere Mono".to_owned(), any.family.clone()];

        assert_eq!(fonts.monospace().unwrap().family, any.family);
    }

    #[test]
    fn fonts_remembered_are_those_found_by_reading_them() {
        let file = env::temp_dir().join(format!("vibeterm-remembered-{}", process::id()));
        let read = Fonts::installed_or_remembered(&file);
        let is_remembered = file.exists();
        let remembered = Fonts::installed_or_remembered(&file);

        let _ = fs::remove_file(file);

        assert!(is_remembered);
        assert_eq!(read.installed, remembered.installed);
        assert_eq!(read.installed, Fonts::installed().installed);
    }

    #[test]
    fn a_typeface_in_use_is_read_once() {
        let fonts = Fonts::installed();

        let Ok(one) = fonts.monospace() else {
            assert!(!is_required());

            return;
        };
        let other = fonts.family(&one.family).unwrap();

        for manner in Manner::ALL {
            assert!(Arc::ptr_eq(one.face(manner), other.face(manner)));
            assert!(other.has(one.face(manner)));
        }
    }

    #[test]
    fn a_letter_a_font_lacks_is_found_in_another_and_an_emoji_in_colour() {
        let fonts = Fonts::installed();

        let Some(emoji) = fonts.covering("🚀", Manner::Plain, true) else {
            assert!(!is_required());

            return;
        };
        let letter = fonts.covering("M", Manner::Plain, false).unwrap();

        assert!(emoji.is_coloured());
        assert!(!letter.is_coloured());
        assert!(fonts.covering("\u{10ffff}", Manner::Plain, false).is_none());
    }
}
