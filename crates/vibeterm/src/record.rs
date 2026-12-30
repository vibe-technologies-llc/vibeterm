use std::{
    env,
    ffi::OsStr,
    fs::{self, DirBuilder, File, OpenOptions, TryLockError},
    io::{self, Read, Write},
    num::NonZeroU16,
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use vibeterm_core::GridSize;
use vibeterm_ui::SplitShape;

use crate::{house::WindowId, places::Places};

pub const VERSION: u32 = 1;
pub const KEPT_FOR: Duration = Duration::from_secs(10);

const DEBOUNCE: Duration = Duration::from_secs(1);
const LONGEST_WAIT_FOR_THE_HOLD: Duration = Duration::from_millis(100);
const ASKS_FOR_THE_HOLD_EVERY: Duration = Duration::from_millis(5);

const MOST_BYTES: u64 = 256 * 1024;
const MOST_WINDOWS: usize = 32;
const MOST_TABS: usize = 64;
const MOST_PANES: usize = 64;
const DEEPEST_SPLIT: usize = 16;
const LEAST_COLUMNS: u16 = 2;
const LEAST_ROWS: u16 = 1;
const MOST_CELLS: u16 = 1000;
const LEAST_SHARE: f32 = 0.05;
const MOST_SHARE: f32 = 0.95;
const FOLDER_MODE: u32 = 0o700;
const FILE_MODE: u32 = 0o600;
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

#[derive(Debug, Error)]
pub enum Fault {
    #[error("the saved windows are from a newer vibeterm (version {version})")]
    FromANewerVibeterm { version: u32 },
    #[error("the saved windows have an unknown version ({version})")]
    UnknownVersion { version: u32 },
    #[error("the saved windows file is larger than {MOST_BYTES} bytes")]
    TooLarge,
    #[error("the saved windows hold {count} windows, more than {MOST_WINDOWS}")]
    TooManyWindows { count: usize },
    #[error("a saved window holds {count} tabs, more than {MOST_TABS}")]
    TooManyTabs { count: usize },
    #[error("a saved tab holds {count} panes, more than {MOST_PANES}")]
    TooManyPanes { count: usize },
    #[error("a saved split is {depth} levels deep, more than {DEEPEST_SPLIT}")]
    TooDeep { depth: usize },
    #[error("a saved window has no tabs")]
    NoTabs,
    #[error("a saved window focuses tab {focused} of {tabs}")]
    FocusedTabOutOfRange { focused: usize, tabs: usize },
    #[error("a saved tab focuses pane {focused} of {panes}")]
    FocusedPaneOutOfRange { focused: usize, panes: usize },
    #[error("a saved window has an invalid size of {columns}x{rows} cells")]
    BadSize { columns: u16, rows: u16 },
    #[error("a saved split has an invalid share ({share})")]
    BadShare { share: f32 },
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not write {}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("the saved windows could not be parsed")]
    Parse(#[from] Box<toml::de::Error>),
    #[error("the saved windows could not be written out")]
    Format(#[from] toml::ser::Error),
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Record {
    pub version: u32,
    #[serde(default)]
    pub windows: Vec<SavedWindow>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SavedWindow {
    pub columns: u16,
    pub rows: u16,
    #[serde(default)]
    pub maximized: bool,
    #[serde(default)]
    pub full_screen: bool,
    #[serde(default)]
    pub focused: usize,
    pub tabs: Vec<SavedTab>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SavedTab {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub focused: usize,
    #[serde(default)]
    pub filled: bool,
    pub split: SavedSplit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    Across,
    Down,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields, tag = "kind", rename_all = "kebab-case")]
pub enum SavedSplit {
    One {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        folder: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        command: Option<String>,
    },
    Two {
        direction: Direction,
        share: f32,
        first: Box<SavedSplit>,
        second: Box<SavedSplit>,
    },
}

#[derive(Deserialize)]
struct Header {
    version: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct RawRecord {
    version: u32,
    #[serde(default)]
    windows: Vec<toml::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
struct RawWindow {
    columns: u16,
    rows: u16,
    #[serde(default)]
    maximized: bool,
    #[serde(default)]
    full_screen: bool,
    #[serde(default)]
    focused: usize,
    tabs: Vec<toml::Value>,
}

impl SavedWindow {
    pub fn cells(&self) -> GridSize {
        GridSize {
            columns: NonZeroU16::new(self.columns.clamp(LEAST_COLUMNS, MOST_CELLS))
                .unwrap_or(GridSize::CLASSIC.columns),
            rows: NonZeroU16::new(self.rows.clamp(LEAST_ROWS, MOST_CELLS))
                .unwrap_or(GridSize::CLASSIC.rows),
        }
    }

    fn fit(mut self) -> Option<Self> {
        if self.tabs.is_empty() {
            tracing::warn!("passing over a window with no tabs when saving");
            return None;
        }

        let columns = self.columns.clamp(LEAST_COLUMNS, MOST_CELLS);
        let rows = self.rows.clamp(LEAST_ROWS, MOST_CELLS);

        if (columns, rows) != (self.columns, self.rows) {
            tracing::warn!(
                "clamping saved window size from {}x{} to {}x{}",
                self.columns,
                self.rows,
                columns,
                rows
            );
            self.columns = columns;
            self.rows = rows;
        }

        self.focused = self.focused.min(self.tabs.len() - 1);

        if self.tabs.len() > MOST_TABS {
            let count = self.tabs.len();
            let start = (self.focused + 1).saturating_sub(MOST_TABS);

            tracing::warn!("saving {MOST_TABS} of {count} tabs in a window");
            self.tabs = self.tabs.drain(start..start + MOST_TABS).collect();
            self.focused -= start;
        }

        self.tabs = self.tabs.into_iter().map(SavedTab::fit).collect();
        Some(self)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Leaf {
    pub folder: Option<String>,
    pub command: Option<String>,
}

impl SavedTab {
    pub fn check(&self) -> Result<(), Fault> {
        let mut panes = 0;

        self.split.check(0, &mut panes)?;

        if self.focused >= panes {
            return Err(Fault::FocusedPaneOutOfRange {
                focused: self.focused,
                panes,
            });
        }

        Ok(())
    }

    pub fn leaves(&self) -> Vec<Leaf> {
        let mut leaves = Vec::new();

        self.split.gather(&mut leaves);
        leaves
    }

    fn fit(self) -> Self {
        if self.check().is_ok() {
            return self;
        }

        tracing::warn!("fitting a saved tab within the record bounds");

        let (split, focused) = self.split.fit_depth(0, Some(self.focused));

        let (split, focused) = split.fit_panes(MOST_PANES, focused);
        let panes = split.leaf_count();

        Self {
            name: self.name,
            focused: focused.unwrap_or(0).min(panes - 1),
            filled: self.filled,
            split,
        }
    }
}

impl SavedSplit {
    fn gather(&self, leaves: &mut Vec<Leaf>) {
        match self {
            Self::One { folder, command } => leaves.push(Leaf {
                folder: folder.clone(),
                command: command.clone(),
            }),

            Self::Two { first, second, .. } => {
                first.gather(leaves);
                second.gather(leaves);
            }
        }
    }

    pub fn from_shape(shape: SplitShape<Leaf>) -> Self {
        match shape {
            SplitShape::One(Leaf { folder, command }) => Self::One { folder, command },

            SplitShape::Two {
                is_across,
                share,
                both,
            } => {
                let [first, second] = *both;

                Self::Two {
                    direction: if is_across {
                        Direction::Across
                    } else {
                        Direction::Down
                    },
                    share,
                    first: Box::new(Self::from_shape(first)),
                    second: Box::new(Self::from_shape(second)),
                }
            }
        }
    }

    pub fn into_shape(self) -> SplitShape<Leaf> {
        match self {
            Self::One { folder, command } => SplitShape::One(Leaf { folder, command }),

            Self::Two {
                direction,
                share,
                first,
                second,
            } => SplitShape::Two {
                is_across: direction == Direction::Across,
                share,
                both: Box::new([first.into_shape(), second.into_shape()]),
            },
        }
    }

    fn check(&self, depth: usize, panes: &mut usize) -> Result<(), Fault> {
        if depth > DEEPEST_SPLIT {
            return Err(Fault::TooDeep { depth });
        }

        match self {
            Self::One { .. } => {
                *panes += 1;

                if *panes > MOST_PANES {
                    return Err(Fault::TooManyPanes { count: *panes });
                }

                Ok(())
            }

            Self::Two {
                share,
                first,
                second,
                ..
            } => {
                if !share.is_finite() || !(LEAST_SHARE..=MOST_SHARE).contains(share) {
                    return Err(Fault::BadShare { share: *share });
                }

                first.check(depth + 1, panes)?;
                second.check(depth + 1, panes)
            }
        }
    }

    fn leaf_count(&self) -> usize {
        match self {
            Self::One { .. } => 1,
            Self::Two { first, second, .. } => first.leaf_count() + second.leaf_count(),
        }
    }

    fn leaf_at(&self, index: usize) -> Option<Self> {
        match self {
            Self::One { .. } => (index == 0).then(|| self.clone()),

            Self::Two { first, second, .. } => {
                let left = first.leaf_count();

                if index < left {
                    first.leaf_at(index)
                } else {
                    second.leaf_at(index - left)
                }
            }
        }
    }

    fn fit_depth(self, depth: usize, focused: Option<usize>) -> (Self, Option<usize>) {
        match self {
            Self::One { .. } => (self, focused.filter(|&index| index == 0)),

            Self::Two {
                direction,
                share,
                first,
                second,
            } => {
                if depth >= DEEPEST_SPLIT {
                    let chosen = focused
                        .and_then(|index| {
                            let left = first.leaf_count();

                            if index < left {
                                first.leaf_at(index)
                            } else {
                                second.leaf_at(index - left)
                            }
                        })
                        .or_else(|| first.leaf_at(0))
                        .unwrap_or(Self::One {
                            folder: None,
                            command: None,
                        });

                    return (chosen, focused.map(|_| 0));
                }

                let share = if share.is_finite() {
                    share.clamp(LEAST_SHARE, MOST_SHARE)
                } else {
                    0.5
                };
                let left_count = first.leaf_count();
                let left_focused = focused.filter(|&index| index < left_count);
                let right_focused = focused.and_then(|index| index.checked_sub(left_count));

                let (first, left_focused) = first.fit_depth(depth + 1, left_focused);
                let (second, right_focused) = second.fit_depth(depth + 1, right_focused);
                let new_left = first.leaf_count();

                let focused = left_focused.or_else(|| right_focused.map(|index| new_left + index));

                (
                    Self::Two {
                        direction,
                        share,
                        first: Box::new(first),
                        second: Box::new(second),
                    },
                    focused,
                )
            }
        }
    }

    fn fit_panes(self, budget: usize, focused: Option<usize>) -> (Self, Option<usize>) {
        let count = self.leaf_count();

        if count <= budget {
            return (self, focused);
        }

        if budget <= 1 {
            let chosen = focused
                .and_then(|index| self.leaf_at(index))
                .or_else(|| self.leaf_at(0))
                .unwrap_or(Self::One {
                    folder: None,
                    command: None,
                });

            return (chosen, focused.map(|_| 0));
        }

        match self {
            Self::One { .. } => (self, focused.filter(|&index| index == 0)),

            Self::Two {
                direction,
                share,
                first,
                second,
            } => {
                let left_count = first.leaf_count();
                let right_count = second.leaf_count();
                let min_left = budget.saturating_sub(right_count).max(1);
                let max_left = (budget - 1).min(left_count);

                let left_budget = if focused.is_some_and(|index| index < left_count) {
                    max_left
                } else {
                    min_left
                };
                let right_budget = budget - left_budget;
                let left_focused = focused.filter(|&index| index < left_count);
                let right_focused = focused.and_then(|index| index.checked_sub(left_count));

                let (first, left_focused) = first.fit_panes(left_budget, left_focused);
                let (second, right_focused) = second.fit_panes(right_budget, right_focused);
                let new_left = first.leaf_count();

                let focused = left_focused.or_else(|| right_focused.map(|index| new_left + index));

                (
                    Self::Two {
                        direction,
                        share,
                        first: Box::new(first),
                        second: Box::new(second),
                    },
                    focused,
                )
            }
        }
    }

    fn clear_commands(&mut self) -> bool {
        match self {
            Self::One { command, .. } => command.take().is_some(),
            Self::Two { first, second, .. } => first.clear_commands() | second.clear_commands(),
        }
    }

    fn clear_folders(&mut self) -> bool {
        match self {
            Self::One { folder, .. } => folder.take().is_some(),
            Self::Two { first, second, .. } => first.clear_folders() | second.clear_folders(),
        }
    }
}

impl Record {
    pub fn parse(text: &str) -> Result<Self, Fault> {
        let header: Header = toml::from_str(text).map_err(|error| Fault::Parse(Box::new(error)))?;

        if header.version > VERSION {
            return Err(Fault::FromANewerVibeterm {
                version: header.version,
            });
        }

        if header.version != VERSION {
            return Err(Fault::UnknownVersion {
                version: header.version,
            });
        }

        let raw: RawRecord = toml::from_str(text).map_err(|error| Fault::Parse(Box::new(error)))?;

        if raw.windows.len() > MOST_WINDOWS {
            return Err(Fault::TooManyWindows {
                count: raw.windows.len(),
            });
        }

        let had_windows = !raw.windows.is_empty();
        let mut windows = Vec::with_capacity(raw.windows.len());
        let mut first_fault = None;

        for value in raw.windows {
            match parse_window(value) {
                Ok(window) => windows.push(window),

                Err(fault) => {
                    tracing::warn!(
                        error = &fault as &dyn std::error::Error,
                        "passing over a saved window"
                    );
                    first_fault.get_or_insert(fault);
                }
            }
        }

        if had_windows && windows.is_empty() {
            return Err(first_fault.unwrap_or(Fault::NoTabs));
        }

        Ok(Self {
            version: raw.version,
            windows,
        })
    }

    pub fn to_toml(&self) -> Result<String, Fault> {
        Ok(toml::to_string(self)?)
    }

    fn fit_for_writing(&self) -> Result<String, Fault> {
        let mut windows: Vec<SavedWindow> = self
            .windows
            .iter()
            .cloned()
            .filter_map(SavedWindow::fit)
            .collect();

        if windows.len() > MOST_WINDOWS {
            tracing::warn!("saving {MOST_WINDOWS} of {} windows", windows.len());
            windows.truncate(MOST_WINDOWS);
        }

        let mut fitted = Self {
            version: self.version,
            windows,
        };

        let mut text = fitted.to_toml()?;

        if text.len() as u64 > MOST_BYTES {
            let mut cleared = false;

            for window in &mut fitted.windows {
                for tab in &mut window.tabs {
                    cleared |= tab.split.clear_commands();
                }
            }

            if cleared {
                tracing::warn!(
                    "leaving out commands so saved windows fit within {MOST_BYTES} bytes"
                );
                text = fitted.to_toml()?;
            }
        }

        if text.len() as u64 > MOST_BYTES {
            let mut cleared = false;

            for window in &mut fitted.windows {
                for tab in &mut window.tabs {
                    cleared |= tab.split.clear_folders();
                }
            }

            if cleared {
                tracing::warn!(
                    "leaving out folders so saved windows fit within {MOST_BYTES} bytes"
                );
                text = fitted.to_toml()?;
            }
        }

        let mut dropped = 0usize;

        while text.len() as u64 > MOST_BYTES && fitted.windows.pop().is_some() {
            dropped += 1;
            text = fitted.to_toml()?;
        }

        if dropped > 0 {
            tracing::warn!(
                "leaving out {dropped} windows so saved windows fit within {MOST_BYTES} bytes"
            );
        }

        Ok(text)
    }
}

fn parse_window(value: toml::Value) -> Result<SavedWindow, Fault> {
    let raw: RawWindow = value
        .try_into()
        .map_err(|error| Fault::Parse(Box::new(error)))?;

    if !(LEAST_COLUMNS..=MOST_CELLS).contains(&raw.columns)
        || !(LEAST_ROWS..=MOST_CELLS).contains(&raw.rows)
    {
        return Err(Fault::BadSize {
            columns: raw.columns,
            rows: raw.rows,
        });
    }

    if raw.tabs.is_empty() {
        return Err(Fault::NoTabs);
    }

    if raw.tabs.len() > MOST_TABS {
        return Err(Fault::TooManyTabs {
            count: raw.tabs.len(),
        });
    }

    if raw.focused >= raw.tabs.len() {
        return Err(Fault::FocusedTabOutOfRange {
            focused: raw.focused,
            tabs: raw.tabs.len(),
        });
    }

    let mut tabs = Vec::with_capacity(raw.tabs.len());
    let mut focused = raw.focused;
    let mut first_fault = None;

    for (index, tab_value) in raw.tabs.into_iter().enumerate() {
        let parsed = tab_value
            .try_into::<SavedTab>()
            .map_err(|error| Fault::Parse(Box::new(error)))
            .and_then(|tab| tab.check().map(|()| tab));

        match parsed {
            Ok(tab) => tabs.push(tab),

            Err(fault) => {
                tracing::warn!(
                    error = &fault as &dyn std::error::Error,
                    "passing over a saved tab"
                );

                if index < raw.focused {
                    focused = focused.saturating_sub(1);
                }

                first_fault.get_or_insert(fault);
            }
        }
    }

    if tabs.is_empty() {
        return Err(first_fault.unwrap_or(Fault::NoTabs));
    }

    Ok(SavedWindow {
        columns: raw.columns,
        rows: raw.rows,
        maximized: raw.maximized,
        full_screen: raw.full_screen,
        focused: focused.min(tabs.len() - 1),
        tabs,
    })
}

pub fn path(places: &Places) -> Option<PathBuf> {
    path_for(
        places.state.as_deref()?,
        env::var_os("WAYLAND_DISPLAY").as_deref(),
        &std::path::absolute(&places.config).ok()?,
        &places.themes,
    )
}

fn path_for(
    state: &Path,
    display: Option<&OsStr>,
    config: &Path,
    themes: &Path,
) -> Option<PathBuf> {
    let mut hash = FNV_OFFSET;

    feed(&mut hash, display.map_or(&[], OsStr::as_bytes));
    feed(&mut hash, config.as_os_str().as_bytes());
    feed(&mut hash, themes.as_os_str().as_bytes());

    state
        .is_absolute()
        .then(|| state.join(format!("windows-{hash:016x}.toml")))
}

fn feed(hash: &mut u64, bytes: &[u8]) {
    for &byte in bytes {
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(FNV_PRIME);
    }

    *hash ^= 0xff;
    *hash = hash.wrapping_mul(FNV_PRIME);
}

pub fn held(path: &Path) -> Option<File> {
    let folder = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from)?;

    held_in(&folder, path)
}

fn held_in(folder: &Path, path: &Path) -> Option<File> {
    let name = path.file_stem()?.to_str()?;
    let hold = folder
        .is_absolute()
        .then(|| folder.join(format!("vibeterm-{name}.lock")))?;
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(FILE_MODE)
        .open(hold)
        .ok()?;
    let until = Instant::now() + LONGEST_WAIT_FOR_THE_HOLD;

    loop {
        match file.try_lock() {
            Ok(()) => return Some(file),

            Err(TryLockError::WouldBlock) if Instant::now() < until => {
                thread::sleep(ASKS_FOR_THE_HOLD_EVERY);
            }

            Err(_) => return None,
        }
    }
}

pub fn read(path: &Path) -> Result<Option<Record>, Fault> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),

        Err(source) => {
            return Err(Fault::Read {
                path: path.to_path_buf(),
                source,
            });
        }
    };

    let metadata = file.metadata().map_err(|source| Fault::Read {
        path: path.to_path_buf(),
        source,
    })?;

    if metadata.len() > MOST_BYTES {
        return Err(Fault::TooLarge);
    }

    let mut text = String::new();

    file.take(MOST_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|source| Fault::Read {
            path: path.to_path_buf(),
            source,
        })?;

    if text.len() as u64 > MOST_BYTES {
        return Err(Fault::TooLarge);
    }

    Record::parse(&text).map(Some)
}

pub fn write(path: &Path, record: &Record) -> Result<(), Fault> {
    static NEXT: AtomicU64 = AtomicU64::new(0);

    let text = record.fit_for_writing()?;
    let write_error = |source| Fault::Write {
        path: path.to_path_buf(),
        source,
    };

    let folder = path.parent().ok_or_else(|| {
        write_error(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path has no parent",
        ))
    })?;

    DirBuilder::new()
        .recursive(true)
        .mode(FOLDER_MODE)
        .create(folder)
        .map_err(write_error)?;

    let _ = fs::set_permissions(folder, fs::Permissions::from_mode(FOLDER_MODE));

    let name = path
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or("windows.toml");
    let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
    let temp = folder.join(format!(".{name}.{}.{sequence}.tmp", process::id()));

    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(FILE_MODE)
        .open(&temp)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&temp, path));

    if let Err(source) = written {
        let _ = fs::remove_file(&temp);

        return Err(write_error(source));
    }

    Ok(())
}

pub fn remove(path: &Path) {
    if let Err(error) = fs::remove_file(path)
        && error.kind() != io::ErrorKind::NotFound
    {
        tracing::warn!(
            error = &error as &dyn std::error::Error,
            "could not remove {}",
            path.display()
        );
    }
}

struct Entry {
    id: WindowId,
    window: SavedWindow,
    closed_at: Option<Instant>,
    touched_at: Instant,
    touched_order: u64,
}

#[derive(Default)]
pub struct Tracker {
    entries: Vec<Entry>,
    next_order: u64,
}

impl Tracker {
    pub fn update(&mut self, id: WindowId, window: SavedWindow, now: Instant) -> bool {
        let mut changed = self.prune(now);

        match self.entries.iter_mut().find(|entry| entry.id == id) {
            Some(entry) => {
                if entry.window != window || entry.closed_at.is_some() {
                    entry.window = window;
                    entry.closed_at = None;
                    entry.touched_at = now;
                    entry.touched_order = self.next_order;
                    self.next_order += 1;
                    changed = true;
                }
            }

            None => {
                let order = self.next_order;

                self.next_order += 1;
                self.entries.push(Entry {
                    id,
                    window,
                    closed_at: None,
                    touched_at: now,
                    touched_order: order,
                });
                changed = true;
            }
        }

        changed
    }

    pub fn close(&mut self, id: WindowId, final_window: Option<SavedWindow>, now: Instant) -> bool {
        let mut changed = false;

        if let Some(window) = final_window {
            match self.entries.iter_mut().find(|entry| entry.id == id) {
                Some(entry) => {
                    if entry.window != window {
                        entry.window = window;
                        entry.touched_at = now;
                        entry.touched_order = self.next_order;
                        self.next_order += 1;
                        changed = true;
                    }
                }

                None => {
                    let order = self.next_order;

                    self.next_order += 1;
                    self.entries.push(Entry {
                        id,
                        window,
                        closed_at: None,
                        touched_at: now,
                        touched_order: order,
                    });
                    changed = true;
                }
            }
        }

        changed |= self.prune_expired(now);

        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.closed_at = Some(now);
        }

        changed
    }

    pub fn prune(&mut self, now: Instant) -> bool {
        if !self.has_open() {
            return false;
        }

        self.prune_expired(now)
    }

    fn prune_expired(&mut self, now: Instant) -> bool {
        let before = self.entries.len();

        self.entries.retain(|entry| {
            entry
                .closed_at
                .is_none_or(|at| now.saturating_duration_since(at) < KEPT_FOR)
        });
        self.entries.len() != before
    }

    pub fn next_expiry(&self) -> Option<Instant> {
        if !self.has_open() {
            return None;
        }

        self.entries
            .iter()
            .filter_map(|entry| entry.closed_at.map(|at| at + KEPT_FOR))
            .min()
    }

    pub fn has_entries(&self) -> bool {
        !self.entries.is_empty()
    }

    pub fn snapshot(&self) -> Record {
        let mut ordered: Vec<&Entry> = self.entries.iter().collect();

        if ordered.len() > MOST_WINDOWS {
            ordered.sort_by(|one, other| {
                (other.touched_at, other.touched_order).cmp(&(one.touched_at, one.touched_order))
            });
            ordered.truncate(MOST_WINDOWS);
        }

        Record {
            version: VERSION,
            windows: ordered
                .into_iter()
                .map(|entry| entry.window.clone())
                .collect(),
        }
    }

    fn has_open(&self) -> bool {
        self.entries.iter().any(|entry| entry.closed_at.is_none())
    }
}

struct Shared {
    enabled: bool,
    tracker: Tracker,
    dirty_since: Option<Instant>,
    remove_file: bool,
    shut: bool,
}

pub struct Recorder {
    shared: Arc<(Mutex<Shared>, Condvar)>,
    writer: Mutex<Option<JoinHandle<()>>>,
    hold: Mutex<Option<File>>,
}

impl Recorder {
    pub fn start(path: PathBuf, hold: File, enabled: bool) -> Self {
        let shared = Arc::new((
            Mutex::new(Shared {
                enabled,
                tracker: Tracker::default(),
                dirty_since: None,
                remove_file: false,
                shut: false,
            }),
            Condvar::new(),
        ));
        let state = Arc::clone(&shared);

        let writer = thread::spawn(move || write_loop(&path, &state));

        Self {
            shared,
            writer: Mutex::new(Some(writer)),
            hold: Mutex::new(Some(hold)),
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        let (lock, wake) = &*self.shared;
        let mut shared = lock.lock();

        if shared.enabled == enabled {
            return;
        }

        shared.enabled = enabled;

        if enabled {
            shared.remove_file = false;

            if shared.tracker.has_entries() {
                shared.dirty_since = Some(Instant::now());
            }
        } else {
            shared.dirty_since = None;
            shared.remove_file = true;
        }

        wake.notify_one();
    }

    pub fn update(&self, id: WindowId, window: SavedWindow) {
        let (lock, wake) = &*self.shared;
        let mut shared = lock.lock();
        let now = Instant::now();

        if shared.tracker.update(id, window, now) && shared.enabled {
            shared.dirty_since.get_or_insert(now);
            wake.notify_one();
        }
    }

    pub fn close(&self, id: WindowId, final_window: Option<SavedWindow>) {
        let (lock, wake) = &*self.shared;
        let mut shared = lock.lock();
        let now = Instant::now();

        let changed = shared.tracker.close(id, final_window, now);

        if shared.enabled {
            if changed {
                shared.dirty_since.get_or_insert(now);
            }

            wake.notify_one();
        }
    }

    pub fn finish(&self) {
        let (lock, wake) = &*self.shared;

        lock.lock().shut = true;
        wake.notify_one();

        if let Some(writer) = self.writer.lock().take() {
            let _ = writer.join();
        }

        self.hold.lock().take();
    }
}

fn write_loop(path: &Path, state: &(Mutex<Shared>, Condvar)) {
    let (lock, wake) = state;
    let mut shared = lock.lock();

    loop {
        if shared.remove_file {
            shared.remove_file = false;
            drop(shared);
            remove(path);
            shared = lock.lock();
            continue;
        }

        let now = Instant::now();

        if shared.enabled {
            if shared.tracker.prune(now) {
                shared.dirty_since.get_or_insert(now);
            }

            if shared.shut {
                let snapshot = shared
                    .tracker
                    .has_entries()
                    .then(|| shared.tracker.snapshot());

                drop(shared);

                if let Some(record) = snapshot
                    && let Err(error) = write(path, &record)
                {
                    tracing::warn!(
                        error = &error as &dyn std::error::Error,
                        "could not save windows"
                    );
                }

                break;
            }

            if shared
                .dirty_since
                .is_some_and(|since| now.saturating_duration_since(since) >= DEBOUNCE)
            {
                shared.dirty_since = None;

                let snapshot = shared
                    .tracker
                    .has_entries()
                    .then(|| shared.tracker.snapshot());

                drop(shared);

                if let Some(record) = snapshot
                    && let Err(error) = write(path, &record)
                {
                    tracing::warn!(
                        error = &error as &dyn std::error::Error,
                        "could not save windows"
                    );
                }

                shared = lock.lock();
                continue;
            }

            let next = [
                shared.dirty_since.map(|since| since + DEBOUNCE),
                shared.tracker.next_expiry(),
            ]
            .into_iter()
            .flatten()
            .min();

            match next {
                Some(deadline) => {
                    wake.wait_until(&mut shared, deadline);
                }

                None => wake.wait(&mut shared),
            }
        } else {
            if shared.shut {
                break;
            }

            wake.wait(&mut shared);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        env,
        ffi::OsStr,
        fs,
        os::unix::fs::PermissionsExt,
        path::Path,
        process,
        time::{Duration, Instant},
    };

    use super::{
        DEEPEST_SPLIT, Direction, FILE_MODE, FOLDER_MODE, Fault, KEPT_FOR, MOST_BYTES, MOST_PANES,
        MOST_TABS, MOST_WINDOWS, Record, SavedSplit, SavedTab, SavedWindow, Tracker, VERSION,
        held_in, path_for, read, write,
    };
    use crate::house::WindowId;

    const V1_FIXTURE: &str = r#"
version = 1

[[windows]]
columns = 120
rows = 36
maximized = true
full-screen = false
focused = 1

[[windows.tabs]]
name = "work"
focused = 0
filled = false

[windows.tabs.split]
kind = "one"
folder = "/home/user/project"

[[windows.tabs]]
focused = 1
filled = true

[windows.tabs.split]
kind = "two"
direction = "across"
share = 0.4

[windows.tabs.split.first]
kind = "one"
folder = "/tmp"

[windows.tabs.split.second]
kind = "one"
"#;

    fn one_window(folder: Option<&str>) -> SavedWindow {
        SavedWindow {
            columns: 110,
            rows: 32,
            maximized: false,
            full_screen: false,
            focused: 0,
            tabs: vec![SavedTab {
                name: None,
                focused: 0,
                filled: false,
                split: SavedSplit::One {
                    folder: folder.map(str::to_owned),
                    command: None,
                },
            }],
        }
    }

    #[test]
    fn fault_stays_small_enough_for_result_large_err() {
        assert!(size_of::<Fault>() <= 128, "{}", size_of::<Fault>());
    }

    #[test]
    fn a_version_one_fixture_is_read_as_written() {
        let record = Record::parse(V1_FIXTURE).unwrap();

        assert_eq!(record.version, 1);
        assert_eq!(record.windows.len(), 1);

        let window = &record.windows[0];

        assert_eq!((window.columns, window.rows), (120, 36));
        assert!(window.maximized && !window.full_screen);
        assert_eq!(window.focused, 1);
        assert_eq!(window.tabs.len(), 2);
        assert_eq!(window.tabs[0].name.as_deref(), Some("work"));
        assert!(window.tabs[1].filled);
        assert_eq!(window.tabs[1].focused, 1);

        let back = Record::parse(&record.to_toml().unwrap()).unwrap();

        assert_eq!(back, record);
    }

    #[test]
    fn a_record_written_to_disk_keeps_its_permissions_and_reads_back() {
        let base = env::temp_dir().join(format!("vibeterm-record-{}", process::id()));
        let folder = base.join("vibeterm");
        let file = folder.join("windows-test.toml");
        let _ = fs::remove_dir_all(&base);

        let record = Record::parse(V1_FIXTURE).unwrap();

        write(&file, &record).unwrap();

        assert_eq!(
            fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
            FOLDER_MODE
        );
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            FILE_MODE
        );
        assert_eq!(read(&file).unwrap(), Some(record));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_record_from_a_newer_vibeterm_or_broken_is_refused() {
        assert!(matches!(
            Record::parse("version = 2\nfuture-key = true\n"),
            Err(Fault::FromANewerVibeterm { version: 2 })
        ));
        assert!(matches!(
            Record::parse("version = 0\n"),
            Err(Fault::UnknownVersion { version: 0 })
        ));
        assert!(matches!(
            Record::parse("not valid toml = ["),
            Err(Fault::Parse(_))
        ));
        assert!(matches!(
            Record::parse("version = 1\n[[windows]]\ncolumns = 1\nrows = 10\ntabs = []\n"),
            Err(Fault::BadSize {
                columns: 1,
                rows: 10
            })
        ));
        assert!(matches!(
            Record::parse("version = 1\n[[windows]]\ncolumns = 80\nrows = 24\ntabs = []\n"),
            Err(Fault::NoTabs)
        ));
    }

    #[test]
    fn a_record_that_is_too_big_or_too_deep_or_has_a_bad_share_is_refused() {
        let base = env::temp_dir().join(format!("vibeterm-record-big-{}", process::id()));
        let file = base.join("big.toml");
        let _ = fs::remove_dir_all(&base);

        fs::create_dir_all(&base).unwrap();
        fs::write(&file, vec![b'a'; (MOST_BYTES + 1) as usize]).unwrap();

        assert!(matches!(read(&file), Err(Fault::TooLarge)));

        let _ = fs::remove_dir_all(&base);

        let too_many_windows = Record {
            version: VERSION,
            windows: (0..=MOST_WINDOWS).map(|_| one_window(None)).collect(),
        };

        assert!(matches!(
            Record::parse(&too_many_windows.to_toml().unwrap()),
            Err(Fault::TooManyWindows { .. })
        ));

        let too_many_tabs = Record {
            version: VERSION,
            windows: vec![SavedWindow {
                tabs: (0..=MOST_TABS)
                    .map(|_| SavedTab {
                        name: None,
                        focused: 0,
                        filled: false,
                        split: SavedSplit::One {
                            folder: None,
                            command: None,
                        },
                    })
                    .collect(),
                ..one_window(None)
            }],
        };

        assert!(matches!(
            Record::parse(&too_many_tabs.to_toml().unwrap()),
            Err(Fault::TooManyTabs { .. })
        ));

        let mut deep = SavedSplit::One {
            folder: None,
            command: None,
        };

        for _ in 0..=DEEPEST_SPLIT {
            deep = SavedSplit::Two {
                direction: Direction::Across,
                share: 0.5,
                first: Box::new(deep),
                second: Box::new(SavedSplit::One {
                    folder: None,
                    command: None,
                }),
            };
        }

        let too_deep = Record {
            version: VERSION,
            windows: vec![SavedWindow {
                tabs: vec![SavedTab {
                    name: None,
                    focused: 0,
                    filled: false,
                    split: deep,
                }],
                ..one_window(None)
            }],
        };

        assert!(matches!(
            Record::parse(&too_deep.to_toml().unwrap()),
            Err(Fault::TooDeep { .. })
        ));

        fn balanced(leaves: usize) -> SavedSplit {
            if leaves <= 1 {
                return SavedSplit::One {
                    folder: None,
                    command: None,
                };
            }

            let half = leaves / 2;

            SavedSplit::Two {
                direction: Direction::Across,
                share: 0.5,
                first: Box::new(balanced(half)),
                second: Box::new(balanced(leaves - half)),
            }
        }

        let too_many_panes = Record {
            version: VERSION,
            windows: vec![SavedWindow {
                tabs: vec![SavedTab {
                    name: None,
                    focused: 0,
                    filled: false,
                    split: balanced(MOST_PANES + 1),
                }],
                ..one_window(None)
            }],
        };

        assert!(matches!(
            Record::parse(&too_many_panes.to_toml().unwrap()),
            Err(Fault::TooManyPanes { .. })
        ));

        for bad in ["nan", "inf", "-inf", "0.0", "1.0", "-0.2", "1.5"] {
            let text = format!(
                "version = 1\n\
                 [[windows]]\ncolumns = 80\nrows = 24\nfocused = 0\n\
                 [[windows.tabs]]\nfocused = 0\n\
                 [windows.tabs.split]\nkind = \"two\"\ndirection = \"across\"\nshare = {bad}\n\
                 [windows.tabs.split.first]\nkind = \"one\"\n\
                 [windows.tabs.split.second]\nkind = \"one\"\n"
            );

            assert!(
                matches!(Record::parse(&text), Err(Fault::BadShare { .. })),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_closed_window_stays_for_ten_seconds_and_the_last_leaves_the_record_as_it_was() {
        let now = Instant::now();
        let first = WindowId::from_raw(1);
        let second = WindowId::from_raw(2);
        let mut tracker = Tracker::default();

        tracker.update(first, one_window(Some("/one")), now);
        tracker.update(second, one_window(Some("/two")), now);

        tracker.close(first, None, now + Duration::from_secs(1));

        assert_eq!(tracker.snapshot().windows.len(), 2);
        assert_eq!(
            tracker.next_expiry(),
            Some(now + Duration::from_secs(1) + KEPT_FOR)
        );
        assert!(!tracker.prune(now + Duration::from_secs(10)));
        assert_eq!(tracker.snapshot().windows.len(), 2);

        assert!(tracker.prune(now + Duration::from_secs(11)));
        assert_eq!(tracker.snapshot().windows.len(), 1);
        assert_eq!(
            tracker.snapshot().windows[0].tabs[0].split,
            SavedSplit::One {
                folder: Some("/two".to_owned()),
                command: None
            }
        );

        tracker.close(second, None, now + Duration::from_secs(12));

        assert_eq!(tracker.next_expiry(), None);
        assert!(!tracker.prune(now + Duration::from_secs(30)));
        assert_eq!(tracker.snapshot().windows.len(), 1);
    }

    #[test]
    fn two_windows_closed_within_ten_seconds_both_stay_in_the_record() {
        let now = Instant::now();
        let first = WindowId::from_raw(1);
        let second = WindowId::from_raw(2);
        let mut tracker = Tracker::default();

        tracker.update(first, one_window(Some("/one")), now);
        tracker.update(second, one_window(Some("/two")), now);
        tracker.close(first, None, now + Duration::from_secs(1));
        tracker.close(second, None, now + Duration::from_secs(4));

        assert_eq!(tracker.snapshot().windows.len(), 2);
    }

    #[test]
    fn only_one_process_at_a_time_holds_the_record() {
        let folder = env::temp_dir().join(format!("vibeterm-hold-{}", process::id()));

        fs::create_dir_all(&folder).unwrap();

        let path = Path::new("/state/windows-1.toml");
        let first = held_in(&folder, path);

        assert!(first.is_some());
        assert!(held_in(&folder, path).is_none());
        assert!(held_in(&folder, Path::new("/state/windows-2.toml")).is_some());

        drop(first);

        assert!(held_in(&folder, path).is_some());

        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn different_displays_and_settings_get_different_record_files() {
        let state = Path::new("/state/vibeterm");
        let themes = Path::new("/config/vibeterm/themes");

        let a = path_for(
            state,
            Some(OsStr::new("wayland-0")),
            Path::new("/config/vibeterm/config.toml"),
            themes,
        );
        let b = path_for(
            state,
            Some(OsStr::new("wayland-1")),
            Path::new("/config/vibeterm/config.toml"),
            themes,
        );
        let c = path_for(
            state,
            Some(OsStr::new("wayland-0")),
            Path::new("/config/vibeterm/other.toml"),
            themes,
        );

        assert!(a.is_some() && b.is_some() && c.is_some());
        assert_ne!(a, b);
        assert_ne!(a, c);
        assert_ne!(b, c);
    }

    #[test]
    fn writing_more_than_thirty_two_windows_or_sixty_four_tabs_reads_back() {
        let base = env::temp_dir().join(format!("vibeterm-record-bounds-{}", process::id()));
        let file = base.join("windows.toml");
        let _ = fs::remove_dir_all(&base);

        let many_windows = Record {
            version: VERSION,
            windows: (0..=MOST_WINDOWS)
                .map(|index| one_window(Some(&format!("/win/{index}"))))
                .collect(),
        };

        write(&file, &many_windows).unwrap();

        let read_back = read(&file).unwrap().unwrap();

        assert_eq!(read_back.windows.len(), MOST_WINDOWS);
        assert_eq!(
            read_back.windows[0].tabs[0].split,
            SavedSplit::One {
                folder: Some("/win/0".to_owned()),
                command: None,
            }
        );

        let many_tabs = Record {
            version: VERSION,
            windows: vec![SavedWindow {
                focused: MOST_TABS,
                tabs: (0..=MOST_TABS)
                    .map(|index| SavedTab {
                        name: Some(format!("tab-{index}")),
                        focused: 0,
                        filled: false,
                        split: SavedSplit::One {
                            folder: None,
                            command: None,
                        },
                    })
                    .collect(),
                ..one_window(None)
            }],
        };

        write(&file, &many_tabs).unwrap();

        let read_back = read(&file).unwrap().unwrap();
        let window = &read_back.windows[0];

        assert_eq!(window.tabs.len(), MOST_TABS);
        assert_eq!(window.focused, MOST_TABS - 1);
        assert_eq!(window.tabs[window.focused].name.as_deref(), Some("tab-64"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn tracker_keeps_the_most_recently_used_windows_within_the_limit() {
        let now = Instant::now();
        let mut tracker = Tracker::default();

        for index in 0..=MOST_WINDOWS {
            tracker.update(
                WindowId::from_raw(index as u64),
                one_window(Some(&format!("/w/{index}"))),
                now + Duration::from_secs(index as u64),
            );
        }

        tracker.update(
            WindowId::from_raw(0),
            one_window(Some("/w/0-latest")),
            now + Duration::from_secs((MOST_WINDOWS + 5) as u64),
        );

        let snapshot = tracker.snapshot();

        assert_eq!(snapshot.windows.len(), MOST_WINDOWS);
        assert_eq!(
            snapshot.windows[0].tabs[0].split,
            SavedSplit::One {
                folder: Some("/w/0-latest".to_owned()),
                command: None,
            }
        );
        assert!(snapshot.windows.iter().all(|window| {
            window.tabs[0].split
                != SavedSplit::One {
                    folder: Some("/w/1".to_owned()),
                    command: None,
                }
        }));
    }

    #[test]
    fn writing_past_the_byte_limit_or_split_limits_still_reads_back() {
        let base = env::temp_dir().join(format!("vibeterm-record-fit-{}", process::id()));
        let file = base.join("windows.toml");
        let _ = fs::remove_dir_all(&base);

        let mut deep = SavedSplit::One {
            folder: Some("/focused".to_owned()),
            command: None,
        };

        for _ in 0..=DEEPEST_SPLIT {
            deep = SavedSplit::Two {
                direction: Direction::Across,
                share: f32::NAN,
                first: Box::new(deep),
                second: Box::new(SavedSplit::One {
                    folder: None,
                    command: None,
                }),
            };
        }

        let unfit = Record {
            version: VERSION,
            windows: vec![SavedWindow {
                columns: 1,
                rows: 2000,
                focused: 0,
                tabs: vec![SavedTab {
                    name: None,
                    focused: 0,
                    filled: false,
                    split: deep,
                }],
                ..one_window(None)
            }],
        };

        write(&file, &unfit).unwrap();

        let read_back = read(&file).unwrap().unwrap();

        assert_eq!(read_back.windows.len(), 1);
        assert_eq!(read_back.windows[0].columns, 2);
        assert_eq!(read_back.windows[0].rows, 1000);

        let huge_folder = "/".to_owned() + &"a".repeat(20_000);
        let oversized = Record {
            version: VERSION,
            windows: (0..20).map(|_| one_window(Some(&huge_folder))).collect(),
        };

        write(&file, &oversized).unwrap();

        assert!(fs::metadata(&file).unwrap().len() <= MOST_BYTES);
        assert!(read(&file).unwrap().is_some());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn reading_passes_over_one_bad_window_or_tab_and_keeps_the_rest() {
        let text = r#"
version = 1

[[windows]]
columns = 100
rows = 30
focused = 0

[[windows.tabs]]
name = "first"
focused = 0

[windows.tabs.split]
kind = "one"
folder = "/one"

[[windows]]
columns = 1
rows = 10
focused = 0
tabs = []

[[windows]]
columns = 90
rows = 25
focused = 2

[[windows.tabs]]
name = "keep-a"
focused = 0

[windows.tabs.split]
kind = "one"

[[windows.tabs]]
name = "bad-share"
focused = 0

[windows.tabs.split]
kind = "two"
direction = "across"
share = 1.5

[windows.tabs.split.first]
kind = "one"

[windows.tabs.split.second]
kind = "one"

[[windows.tabs]]
name = "keep-b"
focused = 0

[windows.tabs.split]
kind = "one"
"#;

        let record = Record::parse(text).unwrap();

        assert_eq!(record.windows.len(), 2);
        assert_eq!(record.windows[0].tabs[0].name.as_deref(), Some("first"));
        assert_eq!(record.windows[1].tabs.len(), 2);
        assert_eq!(record.windows[1].focused, 1);
        assert_eq!(record.windows[1].tabs[0].name.as_deref(), Some("keep-a"));
        assert_eq!(record.windows[1].tabs[1].name.as_deref(), Some("keep-b"));
    }
}
