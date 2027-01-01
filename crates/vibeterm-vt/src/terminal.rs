mod aloud;
mod coasting;
mod commands;
mod control;
mod copying;
mod files;
mod finding;
mod hidden;
mod marking;
mod own;
mod pictures;
mod prompts;
mod searching;
mod skimming;
mod viewing;
mod writing;

use std::{collections::BTreeMap, mem, time::Instant};

pub use aloud::{Caret, LineAloud, ScreenAloud};
use coasting::Coast;
pub use copying::{Copying, Piece, WhatToCopy};
pub use finding::{Found, PathSeen};
pub use hidden::Hidden;
pub use marking::{Sought, Step};
pub use own::{
    Leading, MOST_OWN_PATTERNS, OwnPattern, OwnPatterns, OwnSeen, PassedOver, SeenLines, Unfit,
};
pub use pictures::{Placement, Shown, Spot};
pub use prompts::Reach;
pub use searching::{LineFound, SearchOptions, Searching};
use vibeterm_core::{CellSize, GridSize, Position, Rgb};
use vibeterm_image::{Job, Store};
pub use viewing::{LinkSeen, Scroll};

use crate::{
    Colours, CursorShape, Event, Folder, Grid, Match, Modes, Notification, Parser, Progress,
    Selection, Status,
    history::History,
    parser::{Actor, Sequence, Skimmed},
    reflow::{Mark, fitted},
    screen::{Cursor, Margins, Screen},
    status::Statuses,
};

const TAB: u16 = 8;
const MOST_EVENTS: usize = 1024;
const MOST_REPLIES: usize = 1 << 20;
const MOST_SAVED_COLOURS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub size: GridSize,
    pub cell: CellSize,
    pub scrollback_lines: usize,
    pub cursor: CursorShape,
    pub cursor_blinks: bool,
}

#[derive(Clone, Debug, Default)]
struct Said {
    foreground: Option<Rgb>,
    background: Option<Rgb>,
    cursor: Option<Rgb>,
    selection_background: Option<Rgb>,
    selection_foreground: Option<Rgb>,
    indexed: BTreeMap<u8, Rgb>,
}

#[derive(Debug, Default)]
struct ColourStack {
    slots: Vec<Option<Said>>,
    current: usize,
}

impl ColourStack {
    fn push(&mut self, said: &Said) {
        if self.current < self.slots.len() {
            self.slots[self.current] = Some(said.clone());
            self.current += 1;
        } else if self.slots.len() < MOST_SAVED_COLOURS {
            self.slots.push(Some(said.clone()));
            self.current = self.slots.len();
        } else {
            self.slots.remove(0);
            self.slots.push(Some(said.clone()));
            self.current = MOST_SAVED_COLOURS;
        }
    }

    fn store(&mut self, slot: u16, said: &Said) {
        let Some(place) = usize::from(slot)
            .checked_sub(1)
            .filter(|place| *place < MOST_SAVED_COLOURS)
        else {
            return;
        };

        if self.slots.len() <= place {
            self.slots.resize(place + 1, None);
        }

        self.slots[place] = Some(said.clone());
    }

    fn pop(&mut self) -> Option<Said> {
        let place = self.current.checked_sub(1)?;

        self.current = place;
        self.slots.get(place).and_then(Option::clone)
    }

    fn at(&self, slot: u16) -> Option<Said> {
        let place = usize::from(slot)
            .checked_sub(1)
            .filter(|place| *place < MOST_SAVED_COLOURS)?;

        self.slots.get(place).and_then(Option::clone)
    }

    fn status(&self) -> (usize, usize) {
        (self.current, self.slots.len())
    }
}

#[derive(Debug)]
pub struct Read {
    pub length: usize,
    pub job: Option<Job>,
}

#[derive(Debug)]
pub struct Terminal {
    settings: Settings,
    parser: Parser,
    main: Screen,
    alternate: Screen,
    is_alternate: bool,
    history: History,
    margins: Margins,
    tab_stops: Vec<bool>,
    modes: Modes,
    saved_modes: BTreeMap<u16, bool>,
    other_keys: u8,
    title: String,
    titles: Vec<String>,
    folder: Option<Folder>,
    progress: Progress,
    statuses: Statuses,
    status: Option<Status>,
    running: prompts::Running,
    prompt: Option<prompts::Prompt>,
    commands: prompts::Commands,
    has_been_prompted: bool,
    file: Option<files::Awaited>,
    theme: Colours,
    said: Said,
    saved_colours: ColourStack,
    colours: Colours,
    cursor_shape: CursorShape,
    last_letter: Option<char>,
    synchronized_since: Option<Instant>,
    synchronized_ended: bool,
    events: Vec<Event>,
    replies: Vec<u8>,
    notification: Option<(String, Notification)>,
    pictures: Store,
    placements: Vec<Placement>,
    job: Option<Job>,
    offset: usize,
    unseen: usize,
    part: f32,
    moved: f64,
    is_settled: bool,
    coast: Option<Coast>,
    is_all_changed: bool,
    seen_in: u64,
    selection: Option<Selection>,
    word_breaks: String,
    marker: Option<marking::Marker>,
    skimming: skimming::Skimming,
    matches: Vec<Match>,
    match_shown: usize,
    lines_era: u64,
}

impl Terminal {
    pub fn new(settings: Settings, theme: Colours) -> Self {
        let size = settings.size;

        Self {
            settings,
            parser: Parser::default(),
            main: Screen::new(size),
            alternate: Screen::new(size),
            is_alternate: false,
            history: History::keeping(settings.scrollback_lines),
            margins: Margins::whole(size),
            tab_stops: tab_stops(size),
            modes: Modes {
                cursor_blinks: settings.cursor_blinks,
                ..Modes::default()
            },
            saved_modes: BTreeMap::new(),
            other_keys: 0,
            title: String::new(),
            titles: Vec::new(),
            folder: None,
            progress: Progress::None,
            statuses: Statuses::default(),
            status: None,
            running: prompts::Running::default(),
            prompt: None,
            commands: prompts::Commands::default(),
            has_been_prompted: false,
            file: None,
            colours: theme.clone(),
            theme,
            said: Said::default(),
            saved_colours: ColourStack::default(),
            cursor_shape: settings.cursor,
            last_letter: None,
            synchronized_since: None,
            synchronized_ended: false,
            events: Vec::new(),
            replies: Vec::new(),
            notification: None,
            pictures: Store::default(),
            placements: Vec::new(),
            job: None,
            offset: 0,
            unseen: 0,
            part: 0.0,
            moved: 0.0,
            is_settled: false,
            coast: None,
            is_all_changed: true,
            seen_in: 0,
            selection: None,
            word_breaks: viewing::BREAKS_WORDS.to_owned(),
            marker: None,
            skimming: skimming::Skimming::default(),
            matches: Vec::new(),
            match_shown: 0,
            lines_era: 0,
        }
    }

    pub fn read(&mut self, bytes: &[u8]) -> Read {
        let mut parser = mem::take(&mut self.parser);

        self.synchronized_ended = false;

        let length = parser.read(bytes, self);

        self.parser = parser;

        Read {
            length,
            job: self.job.take(),
        }
    }

    pub fn size(&self) -> GridSize {
        self.settings.size
    }

    pub fn cell(&self) -> CellSize {
        self.settings.cell
    }

    pub fn modes(&self) -> &Modes {
        &self.modes
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn folder(&self) -> Option<&Folder> {
        self.folder.as_ref()
    }

    pub fn forget_the_folder(&mut self) {
        self.folder = None;
    }

    pub fn progress(&self) -> Progress {
        self.progress
    }

    pub fn status(&self) -> Option<&Status> {
        self.status.as_ref()
    }

    pub fn colours(&self) -> &Colours {
        &self.colours
    }

    pub fn is_alternate(&self) -> bool {
        self.is_alternate
    }

    pub fn keyboard_flags(&self) -> u8 {
        self.screen().keyboard_flags()
    }

    pub fn other_keys(&self) -> u8 {
        self.other_keys
    }

    pub fn cursor(&self) -> Position {
        self.screen().cursor.at
    }

    pub fn grid(&self) -> &Grid {
        &self.screen().grid
    }

    pub fn synchronized_since(&self) -> Option<Instant> {
        self.synchronized_since
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        mem::take(&mut self.events)
    }

    pub fn take_replies(&mut self) -> Vec<u8> {
        mem::take(&mut self.replies)
    }

    pub fn wear(&mut self, theme: Colours) {
        let was_dark = self.theme.is_dark();

        self.theme = theme;
        self.colour_again();

        if self.modes.appearance_told && was_dark != self.theme.is_dark() {
            self.tell_appearance();
        }
    }

    pub fn use_cursor(&mut self, shape: CursorShape, blinks: bool) {
        self.settings.cursor = shape;
        self.settings.cursor_blinks = blinks;
        self.cursor_shape = shape;
        self.modes.cursor_blinks = blinks;
    }

    pub fn keep_lines(&mut self, most: usize) {
        self.settings.scrollback_lines = most;
        self.history.keep_at_most(most);
        self.offset = self.offset.min(self.history.len());
        self.settle();
        self.is_all_changed = true;
    }

    pub fn break_words_at(&mut self, letters: &str) {
        self.word_breaks = letters.to_owned();
    }

    pub fn resize(&mut self, size: GridSize, cell: CellSize) {
        let was = self.settings.size;

        self.settings.size = size;
        self.settings.cell = cell;
        self.is_all_changed = true;

        if size == was {
            return;
        }

        self.offset = 0;
        self.settle();
        self.selection = None;
        self.marker = None;
        self.prompt = None;
        self.matches.clear();
        self.lines_era = self.lines_era.wrapping_add(1);
        self.margins = Margins::whole(size);
        self.tab_stops = tab_stops(size);

        self.wrap_main_again(size);
        self.alternate.grid.cut_to(size);

        for screen in [&mut self.main, &mut self.alternate] {
            for cursor in [&mut screen.cursor, &mut screen.saved] {
                cursor.wraps_next = cursor.at.column >= size.columns.get();
                cursor.at.row = cursor.at.row.min(size.rows.get() - 1);
                cursor.at.column = cursor.at.column.min(size.columns.get() - 1);
            }
        }

        if self.modes.resize_told {
            self.tell_size();
        }
    }

    fn wrap_main_again(&mut self, size: GridSize) {
        let first = self.history.end();
        let mark = |cursor: &Cursor| Mark {
            line: first + u64::from(cursor.at.row),
            column: cursor.at.column + u16::from(cursor.wraps_next),
        };

        let mut marks = vec![mark(&self.main.cursor), mark(&self.main.saved)];

        marks.extend(
            self.placements
                .iter()
                .filter(|placement| !placement.on_alternate)
                .map(|placement| placement.anchor),
        );

        let old = mem::replace(&mut self.main.grid, Grid::new(size));
        let rows = fitted(&mut self.history, old.into_rows(), size, &mut marks);

        self.main.grid = Grid::of(size, rows);

        let first = self.history.end();
        let position = |mark: Mark| Position {
            row: u16::try_from(mark.line.saturating_sub(first)).unwrap_or(u16::MAX),
            column: mark.column,
        };

        self.main.cursor.at = position(marks[0]);
        self.main.saved.at = position(marks[1]);

        self.placements
            .iter_mut()
            .filter(|placement| !placement.on_alternate)
            .zip(&marks[2..])
            .for_each(|(placement, mark)| {
                placement.anchor = Mark {
                    column: mark.column.min(size.columns.get() - 1),
                    ..*mark
                };
                placement.scrolled_past = None;
            });
    }

    fn colour_again(&mut self) {
        self.colours = self.theme.clone();
        self.colours.foreground = self.said.foreground.unwrap_or(self.theme.foreground);
        self.colours.background = self.said.background.unwrap_or(self.theme.background);
        self.colours.cursor = self.said.cursor.unwrap_or(self.theme.cursor);
        self.colours.selection_background = self
            .said
            .selection_background
            .unwrap_or(self.theme.selection_background);
        self.colours.selection_foreground = self
            .said
            .selection_foreground
            .or(self.theme.selection_foreground);

        for (index, colour) in &self.said.indexed {
            self.colours.indexed[usize::from(*index)] = *colour;
        }

        self.is_all_changed = true;
    }

    fn push_colour_slot(&mut self, slot: u16) {
        if slot == 0 {
            self.saved_colours.push(&self.said);
        } else {
            self.saved_colours.store(slot, &self.said);
        }
    }

    fn pop_colour_slot(&mut self, slot: u16) {
        let restored = if slot == 0 {
            self.saved_colours.pop()
        } else {
            self.saved_colours.at(slot)
        };

        if let Some(said) = restored {
            self.said = said;
            self.colour_again();
        }
    }

    fn tell(&mut self, event: Event) {
        if self.events.len() < MOST_EVENTS {
            self.events.push(event);
        }
    }

    fn reply(&mut self, text: &str) {
        if self.replies.len() + text.len() <= MOST_REPLIES {
            self.replies.extend_from_slice(text.as_bytes());
        }
    }

    fn screen(&self) -> &Screen {
        if self.is_alternate {
            &self.alternate
        } else {
            &self.main
        }
    }

    fn screen_mut(&mut self) -> &mut Screen {
        if self.is_alternate {
            &mut self.alternate
        } else {
            &mut self.main
        }
    }

    fn first_line_on_screen(&self) -> u64 {
        if self.is_alternate {
            0
        } else {
            self.history.end()
        }
    }

    fn reset(&mut self) {
        let theme = self.theme.clone();
        let parser = mem::take(&mut self.parser);
        let mut fresh = Self::new(self.settings, theme);

        self.history.clear();
        mem::swap(&mut fresh.history, &mut self.history);
        mem::swap(&mut fresh.events, &mut self.events);
        mem::swap(&mut fresh.replies, &mut self.replies);
        fresh.parser = parser;
        fresh.lines_era = self.lines_era.wrapping_add(1);

        *self = fresh;
        self.tell(Event::Titled(String::new()));
        self.tell(Event::Progressed(Progress::None));
        self.tell(Event::StatusChanged(None));
        self.tell(Event::Pointed(None));
    }
}

impl Actor for Terminal {
    fn text(&mut self, run: &str) {
        self.write(run);
    }

    fn plain_text(&mut self, run: &[u8]) {
        self.write_ascii(run);
    }

    fn control(&mut self, control: u8) {
        self.do_control(control);
    }

    fn escape(&mut self, intermediates: &[u8], last: u8) {
        self.do_escape(intermediates, last);
    }

    fn control_sequence(&mut self, sequence: &Sequence) {
        self.do_sequence(sequence);
    }

    fn device_string(&mut self, sequence: &Sequence, data: &[u8]) {
        self.do_device_string(sequence, data);
    }

    fn system_command(&mut self, command: &[u8], ended_by_bell: bool) {
        self.do_system_command(command, ended_by_bell);
    }

    fn application_command(&mut self, command: &[u8]) {
        self.do_picture_command(command);
    }

    fn skim_whole_lines(&mut self, bytes: &[u8]) -> Skimmed {
        self.skim(bytes)
    }

    fn wants_a_pause(&self) -> bool {
        self.job.is_some() || self.synchronized_ended
    }
}

fn tab_stops(size: GridSize) -> Vec<bool> {
    (0..size.columns.get())
        .map(|column| column % TAB == 0)
        .collect()
}
