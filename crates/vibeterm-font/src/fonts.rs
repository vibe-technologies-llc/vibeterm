use std::{
    collections::HashMap,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock, Weak,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use harfrust::{Feature, Tag};
use parking_lot::Mutex;
use swash::{Attributes, FontRef, StringId, Style};

use crate::{
    Error, Face, Hinting, Manner, Result,
    preferences::Preferences,
    remembered::{Folder, Remembered, remember},
    sfnt::{tables_alone, tables_of},
};

const NAMING: [&[u8; 4]; 4] = [b"name", b"OS/2", b"post", b"head"];
const MAPPING: [&[u8; 4]; 2] = [b"cmap", b"head"];
const COLOURED: [&[u8; 4]; 3] = [b"CBDT", b"COLR", b"sbix"];
const A_LETTER: u32 = 'M' as u32;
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
    typefaces: Mutex<HashMap<(String, Styles), Weak<Faces>>>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Weights {
    pub plain: u16,
    pub bold: u16,
}

#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Styles {
    pub bold: Option<String>,
    pub italic: Option<String>,
    pub bold_italic: Option<String>,
    pub weights: Weights,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            plain: 400,
            bold: 700,
        }
    }
}

impl Weights {
    const fn of(self, manner: Manner) -> u16 {
        if manner.is_bold() {
            self.bold
        } else {
            self.plain
        }
    }
}

impl Styles {
    fn family_of(&self, manner: Manner) -> Option<&str> {
        match manner {
            Manner::Plain => None,
            Manner::Bold => self.bold.as_deref(),
            Manner::Italic => self.italic.as_deref(),
            Manner::BoldItalic => self.bold_italic.as_deref(),
        }
    }

    pub fn families(&self) -> impl Iterator<Item = &str> {
        [&self.bold, &self.italic, &self.bold_italic]
            .into_iter()
            .flatten()
            .map(String::as_str)
    }
}

impl Fonts {
    pub fn installed() -> Self {
        let preferences = Preferences::of_the_desktop();
        let found = Remembered::default().found_again(&preferences.folders, names_in);

        Self::with(preferences, found.folders)
    }

    pub fn installed_or_remembered(file: &Path) -> Self {
        let preferences = Preferences::of_the_desktop();
        let found = Remembered::read(file).found_again(&preferences.folders, names_in);

        if found.is_news {
            let _ = remember(&found.folders, file);
        }

        Self::with(preferences, found.folders)
    }

    fn with(preferences: Preferences, folders: Vec<Folder>) -> Self {
        let mut installed: Vec<Installed> = folders
            .into_iter()
            .flat_map(|folder| folder.files)
            .flat_map(|file| file.faces)
            .collect();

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
        self.family_in(family, &Styles::default())
    }

    pub fn family_in(&self, family: &str, styles: &Styles) -> Result<Typeface> {
        self.typeface(family, styles)
            .ok_or_else(|| Error::FamilyMissing {
                family: family.to_owned(),
            })?
    }

    pub fn has(&self, family: &str) -> bool {
        self.of_the_family(&spelled(family)).next().is_some()
    }

    pub fn interface(&self) -> Option<Typeface> {
        const FIRST: [&str; 2] = ["Inter", "Inter Variable"];

        FIRST
            .into_iter()
            .chain(self.preferences.proportional.iter().map(String::as_str))
            .find_map(|family| self.typeface(family, &Styles::default())?.ok())
    }

    pub fn monospace(&self) -> Result<Typeface> {
        self.monospace_in(&Styles::default())
    }

    pub fn monospace_in(&self, styles: &Styles) -> Result<Typeface> {
        for family in &self.preferences.monospace {
            if self.writes_letters(family)
                && let Some(found) = self.typeface(family, styles)
            {
                return found;
            }
        }

        self.installed
            .iter()
            .filter(|face| face.is_monospaced)
            .filter_map(|face| face.families.first())
            .find(|family| self.writes_letters(family))
            .and_then(|family| self.typeface(family, styles))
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

    pub fn covering(
        &self,
        letters: &str,
        manner: Manner,
        is_wide: bool,
        before: &[String],
    ) -> Option<Arc<Face>> {
        let coverage = self.coverage.get_or_init(|| self.read_coverage());
        let wants_colour = !letters.contains('\u{fe0e}')
            && (letters.contains('\u{fe0f}') || letters.chars().any(is_an_emoji));
        let wanted: Vec<u32> = letters
            .chars()
            .filter(|letter| !is_ignorable(*letter))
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
                    before
                        .iter()
                        .position(|family| face.is_of(family))
                        .unwrap_or(before.len()),
                    !is_wide && face.is_wide(),
                    self.rank(face, wants_colour),
                    face.distance(manner, Weights::default()),
                )
            })?;

        if let Some(face) = self.read.lock().get(&(place, manner)) {
            return Some(Arc::clone(face));
        }

        let face = Arc::new(Face::read(face, manner, Weights::default().of(manner)).ok()?);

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

    fn of_the_family(&self, wanted: &str) -> impl Iterator<Item = &Installed> {
        self.installed
            .iter()
            .filter(move |face| face.families.iter().any(|named| is_spelled(named, wanted)))
    }

    fn typeface(&self, family: &str, styles: &Styles) -> Option<Result<Typeface>> {
        let wanted = spelled(family);
        let nearest_in = |family: &str, manner: Manner| {
            self.of_the_family(family)
                .min_by_key(|face| face.distance(manner, styles.weights))
        };

        let nearest = |manner: Manner| {
            styles
                .family_of(manner)
                .and_then(|family| nearest_in(&spelled(family), manner))
                .or_else(|| nearest_in(&wanted, manner))
        };
        let plain = nearest(Manner::Plain)?;
        let family = plain.families.first()?.clone();

        let typeface = |faces| Typeface {
            family,
            faces,
            fallback: Arc::default(),
            features: Arc::default(),
        };
        let known_as = (wanted.clone(), styles.clone());

        let mut typefaces = self.typefaces.lock();

        if let Some(faces) = typefaces.get(&known_as).and_then(Weak::upgrade) {
            return Some(Ok(typeface(faces)));
        }

        let read = match Face::read(plain, Manner::Plain, styles.weights.plain) {
            Ok(read) => read,
            Err(error) => return Some(Err(error)),
        };
        let faces = Arc::new(Faces {
            plain: Arc::new(read),
            others: Manner::ALL.map(|manner| Later {
                from: nearest(manner).unwrap_or(plain).clone(),
                weight: styles.weights.of(manner),
                read: OnceLock::new(),
            }),
        });

        typefaces.retain(|_, faces| faces.strong_count() > 0);
        typefaces.insert(known_as, Arc::downgrade(&faces));
        Some(Ok(typeface(faces)))
    }

    fn writes_letters(&self, family: &str) -> bool {
        self.installed
            .iter()
            .filter(|face| face.families.iter().any(|named| named == family))
            .min_by_key(|face| face.distance(Manner::Plain, Weights::default()))
            .is_some_and(|face| read_coverage(face).has(A_LETTER))
    }

    fn read_coverage(&self) -> Vec<Coverage> {
        in_parallel(&self.installed, read_coverage)
    }
}

#[derive(Debug)]
struct Later {
    from: Installed,
    weight: u16,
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
    pub(crate) fallback: Arc<[String]>,
    pub(crate) features: Arc<[Feature]>,
}

impl Typeface {
    pub fn falling_back_on(self, families: &[String]) -> Self {
        Self {
            fallback: families.into(),
            ..self
        }
    }

    #[cfg(test)]
    pub(crate) fn of_one(face: Face, from: &Installed) -> Self {
        Self {
            family: String::new(),
            faces: Arc::new(Faces {
                plain: Arc::new(face),
                others: Manner::ALL.map(|_| Later {
                    from: from.clone(),
                    weight: from.weight,
                    read: OnceLock::from(None),
                }),
            }),
            fallback: Arc::default(),
            features: Arc::default(),
        }
    }

    pub fn with_features(self, features: &[([u8; 4], u16)]) -> Self {
        Self {
            features: features
                .iter()
                .map(|(tag, value)| Feature::new(Tag::new(tag), u32::from(*value), ..))
                .collect(),
            ..self
        }
    }

    pub fn fallback(&self) -> &Arc<[String]> {
        &self.fallback
    }

    pub fn face(&self, manner: Manner) -> &Arc<Face> {
        let Faces { plain, others } = &*self.faces;

        if manner == Manner::Plain {
            return plain;
        }

        let Later { from, weight, read } = &others[manner as usize];

        read.get_or_init(|| Face::read(from, manner, *weight).ok().map(Arc::new))
            .as_ref()
            .unwrap_or(plain)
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
    letters_of(family).collect()
}

fn is_spelled(family: &str, wanted: &str) -> bool {
    let begins_apart = family
        .bytes()
        .zip(wanted.bytes())
        .next()
        .is_some_and(|(ours, theirs)| {
            ours.is_ascii_alphanumeric() && !ours.eq_ignore_ascii_case(&theirs)
        });

    !begins_apart && letters_of(family).eq(wanted.chars())
}

fn letters_of(family: &str) -> impl Iterator<Item = char> {
    family
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
}

impl Installed {
    fn is_of(&self, family: &str) -> bool {
        let wanted = spelled(family);

        self.families.iter().any(|named| is_spelled(named, &wanted))
    }

    fn is_wide(&self) -> bool {
        self.families.iter().any(|family| family.contains("CJK"))
    }

    fn distance(&self, manner: Manner, weights: Weights) -> (bool, u16) {
        (
            self.is_slanted != manner.is_italic(),
            self.weight.abs_diff(weights.of(manner)),
        )
    }
}

impl Coverage {
    fn has(&self, letter: u32) -> bool {
        let after = self.ranges.partition_point(|(first, _)| *first <= letter);

        after > 0 && self.ranges[after - 1].1 >= letter
    }
}

fn names_in(files: &[PathBuf]) -> Vec<Vec<Installed>> {
    in_parallel(files, |path| read_names(path))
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
    let Ok(tables) = tables_of(&face.path, face.index, &MAPPING) else {
        return Coverage::default();
    };
    let Some(font) = FontRef::from_index(&tables, 0) else {
        return Coverage::default();
    };

    let mut letters = Vec::new();

    font.charmap().enumerate(|letter, glyph| {
        if glyph != 0 && letter <= u32::from(char::MAX) {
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

pub(crate) fn is_ignorable(letter: char) -> bool {
    matches!(
        letter,
        '\u{00ad}'
            | '\u{034f}'
            | '\u{061c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fff8}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e0000}'..='\u{e0fff}'
    )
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

    use std::{
        env, fs,
        path::PathBuf,
        process,
        sync::{Arc, OnceLock},
    };

    use super::{Coverage, Fonts, Installed, Styles, Weights};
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
        assert!(none.covering("a", Manner::Plain, false, &[]).is_none());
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
    fn a_manner_is_written_in_the_family_and_the_weight_chosen_for_it() {
        let fonts = Fonts::installed();

        let Ok(usual) = fonts.monospace() else {
            assert!(!is_required());

            return;
        };
        let families = fonts.monospace_families();

        let Some(other) = families.into_iter().find(|family| *family != usual.family) else {
            return;
        };

        let styles = Styles {
            italic: Some(other.to_owned()),
            weights: Weights {
                bold: 500,
                ..Weights::default()
            },
            ..Styles::default()
        };
        let chosen = fonts.family_in(&usual.family, &styles).unwrap();
        let its_own = fonts.family(other).unwrap();

        assert_eq!(chosen.family, usual.family);
        assert_eq!(
            chosen.face(Manner::Italic).data(),
            its_own.face(Manner::Italic).data()
        );
        assert!(!chosen.face(Manner::Bold).is_thickened);
        assert!(fonts.has(other));
        assert!(!fonts.has("Nowhere Mono"));
    }

    #[test]
    fn a_family_chosen_to_fall_back_on_comes_before_the_others() {
        let fonts = Fonts::installed();
        let families = fonts.families();

        let Some(usual) = fonts.covering("A", Manner::Plain, false, &[]) else {
            assert!(!is_required());

            return;
        };
        let other = families.into_iter().find_map(|family| {
            let face = fonts.covering("A", Manner::Plain, false, &[family.to_owned()])?;

            (!Arc::ptr_eq(&face, &usual)).then_some(face)
        });

        assert!(other.is_some());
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

    fn a_font_found() -> Option<Vec<u8>> {
        match Fonts::installed().monospace() {
            Ok(typeface) => Some(typeface.face(Manner::Plain).data().to_vec()),

            Err(_) => {
                assert!(!is_required());
                None
            }
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("vibeterm-{name}-{}", process::id()));

        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn installed_as(family: &str, path: PathBuf) -> Installed {
        Installed {
            path,
            index: 0,
            families: vec![family.to_owned()],
            weight: 400,
            is_slanted: false,
            is_monospaced: true,
        }
    }

    fn knowing(installed: Vec<Installed>, coverage: Vec<Coverage>) -> Fonts {
        Fonts {
            installed,
            coverage: OnceLock::from(coverage),
            ..Fonts::default()
        }
    }

    fn covering_the_letters(is_coloured: bool) -> Coverage {
        Coverage {
            ranges: vec![(0x20, 0x2fff)],
            is_coloured,
        }
    }

    #[test]
    fn a_letter_asked_for_without_colour_is_looked_for_in_a_font_without_it() {
        let Some(font) = a_font_found() else {
            return;
        };
        let folder = scratch("colourless");
        let plain = folder.join("plain.ttf");
        let coloured = folder.join("coloured.ttf");

        fs::write(&plain, &font).unwrap();
        fs::write(&coloured, &font).unwrap();

        let taken = |letters: &str, is_there_a_plain_one: bool| {
            let mut installed = vec![installed_as("Coloured", coloured.clone())];
            let mut coverage = vec![covering_the_letters(true)];

            if is_there_a_plain_one {
                installed.push(installed_as("Plain", plain.clone()));
                coverage.push(covering_the_letters(false));
            }

            let fonts = knowing(installed, coverage);

            fonts.covering(letters, Manner::Plain, false, &[]).unwrap();

            let place = fonts.read.lock().keys().next().unwrap().0;

            fonts.installed[place].families[0].clone()
        };

        assert_eq!(taken("\u{26a1}", true), "Coloured");
        assert_eq!(taken("\u{26a1}\u{fe0f}", true), "Coloured");
        assert_eq!(taken("\u{26a1}\u{fe0e}", true), "Plain");
        assert_eq!(taken("\u{a9}", true), "Plain");
        assert_eq!(taken("\u{a9}\u{fe0f}", true), "Coloured");
        assert_eq!(taken("\u{a9}\u{fe0e}", true), "Plain");
        assert_eq!(taken("\u{26a1}\u{fe0e}", false), "Coloured");

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_letter_a_font_lacks_is_found_in_another_and_an_emoji_in_colour() {
        let fonts = Fonts::installed();

        let Some(emoji) = fonts.covering("🚀", Manner::Plain, true, &[]) else {
            assert!(!is_required());

            return;
        };
        let letter = fonts.covering("M", Manner::Plain, false, &[]).unwrap();

        assert!(emoji.is_coloured());
        assert!(!letter.is_coloured());
        assert!(
            fonts
                .covering("\u{10ffff}", Manner::Plain, false, &[])
                .is_none()
        );
    }
}
