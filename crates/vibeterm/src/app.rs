mod awaiting;
mod by_letters;
mod carrying;
mod closing;
mod flick;
mod keyboard;
mod marking;
mod measuring;
mod menu;
mod palette;
mod panes;
mod pointer;
mod reaching;
mod restoring;
mod settings;
mod speaking;
mod tabs;
mod telling;
mod touch;
mod watched;

use std::{
    collections::HashMap,
    mem,
    path::PathBuf,
    process,
    sync::Arc,
    time::{Duration, Instant},
};

pub use carrying::Moved;
use carrying::{Carrying, WayOut};
use closing::Shut;
use measuring::Measuring;
use menu::{Awaited, Deed};
use palette::{Choice, Purpose};
use pointer::Pointer;
use touch::Touches;
use vibeterm_config::{Bound, Config, Overrides, PasteWarning, Settings, Start};
use vibeterm_core::{CellSize, GridSize, Key, KeyEvent, Modifiers};
use vibeterm_font::{Fonts, Hinting, Lettering, Prose, Styles, Typeface, Weights, pixels_of};
use vibeterm_pty::Program;
use vibeterm_render::{Hand, Marks, interface_measure, metrics_at};
use vibeterm_theme::Theme;
use vibeterm_ui::{
    CARD_RADIUS, ChromeLook, Landing, Mark, Measure, Menu, Message, Palette, Pane, PaneId, Panel,
    Question, Reading, Rect, Rename, Room, Scrollbar, Search, Secret, Seen, Side, Sketch, TabId,
    Tabs, Tiled, Tiles, Wear, draw_what_is_pulled, production_line,
};
use vibeterm_vk::Wanted;
use vibeterm_vt::{Colours, Event as Said, OwnPatterns, SearchOptions};
use vibeterm_wayland::{
    Arrived, Begins, Can, Clipboard, Configured, Event, PointerShape, SCALE_ONE, Shown, Source,
    States, Window,
};
use watched::Watched;

use crate::{
    aloud::Voice,
    app_id,
    beginning::Making,
    bell::{Bells, Ways},
    desktop::Notice,
    drawing::{Artist, draw},
    error::Result,
    folders::Folders,
    house::{Address, Dragging, Environment, House, Opening, WindowId},
    joining::Waiter,
    layout::{Arranged, Extent, Layout, Place},
    layouts,
    loaded::{Loaded, in_a_line},
    motion::Motions,
    news::{Asked, Heard, Herald, News, NoticeClosed, Pressed},
    record::SavedWindow,
    remote::Connection,
    scrollback::TempFile,
    searching::{Searcher, Wide},
    seeking::{Seeker, Sought, Thing, Wanted as Sees},
    shell::Shell,
    stage::{Fade, Frame, OnScreen, Stage, Writing},
    telling::ToldOrder,
    transfer::Transfer,
};

const A_FRAME_OF_A_FADE: Duration = Duration::from_millis(16);
const NAME: &str = "vibeterm";
const SETTLES_IN: Duration = Duration::from_millis(60);
const LONGEST_FAREWELL: Duration = Duration::from_secs(1);
const LEAST_WIDTH: u32 = 320;
const LEAST_HEIGHT: u32 = 160;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Measured {
    grid: GridSize,
    cell: CellSize,
    window: (u32, u32),
}

struct Open {
    shell: Arc<Shell>,
    pointer: Option<PointerShape>,
    watched: Watched,
    waited_for_by: Option<Waiter>,
    connection: Option<Connection>,
    connected_from: Option<PathBuf>,
    is_lost: bool,
    secret: Option<Secret>,
    temp_file: Option<TempFile>,
    transfer: Option<Transfer>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Asking {
    Close(Closing),
    Paste {
        tab: TabId,
        pane: Option<PaneId>,
        text: String,
    },
    Connect(Connection),
    Send(Connection, Transfer),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Closing {
    Tab(TabId),
    Several(Vec<TabId>),
    Pane(PaneId),
    Window,
}

struct Fading {
    wear: Wear,
    colours: Arc<Colours>,
    began: Instant,
}

struct Searching {
    pane: PaneId,
    serial: u64,
    steps: isize,
}

enum OpenKind {
    Tab {
        program: Program,
        connection: Option<Connection>,
        temp_file: Option<TempFile>,
    },
    Split {
        program: Program,
        connection: Option<Connection>,
        side: Side,
    },
    Window,
}

enum HeldInput {
    Key(KeyEvent),
    Text(String),
}

struct AwaitedOpen {
    serial: u64,
    from: PaneId,
    until: Instant,
    kind: OpenKind,
    held: Vec<HeldInput>,
}

struct Dress {
    config: Config,
    themes: Vec<(String, Theme)>,
    theme: Theme,
    wear: Wear,
    typeface: Typeface,
    interface: Arc<Prose>,
    bound: Bound,
    labels: Arc<OwnPatterns>,
    is_dark: bool,
    is_still: bool,
    zoom: f32,
    tried: Option<String>,
    hinting: Hinting,
    options: Arc<Overrides>,
    held: Vec<String>,
}

struct Worn {
    dress: Dress,
    faults: Vec<String>,
}

struct App {
    house: Arc<House>,
    id: WindowId,
    window: Window,
    stage: Arc<Stage>,
    herald: Herald,
    news: Heard,
    host: String,
    families: Vec<String>,
    interface_families: Vec<String>,
    dress: Dress,
    program: Option<Program>,
    first_folder: Option<PathBuf>,
    environment: Option<Environment>,
    waited_for_by: Option<Waiter>,
    restored: Option<SavedWindow>,
    has_started: bool,
    record_dirty: bool,
    records_at: Option<Instant>,

    extent: Extent,
    floating: (u32, u32),
    asked_size: Option<GridSize>,
    serial: Option<u32>,
    written: u64,
    measure: Measure,
    cell: CellSize,
    layout: Layout,

    tabs: Tabs,
    open: HashMap<PaneId, Open>,
    shut: Vec<Shut>,
    temp_files: Vec<TempFile>,
    title: String,
    fixed_title: Option<String>,
    told_the_focus: Option<PaneId>,

    carrying: Option<Carrying>,
    guest: Option<Dragging>,
    guest_at: Option<(f32, f32)>,
    landing: Option<Landing>,
    landed: Option<Landing>,
    way_out: WayOut,
    drops_on: Option<PaneId>,
    fading: Option<Fading>,
    bells: Bells,

    pointer: Pointer,
    touches: Touches,
    held: Modifiers,
    swallowed: Vec<Key>,
    spent: Vec<Key>,
    awaiting: Option<awaiting::Awaiting>,
    pressed_in: Vec<(Key, Vec<PaneId>)>,
    drawn_hearing: Vec<PaneId>,
    composing: String,
    typed_at: Option<Rect>,
    question: Option<Question<Asking>>,
    rename: Option<Rename>,
    search: Option<Search>,
    searching: Option<Searching>,
    search_options: SearchOptions,
    mark_search: marking::MarkSearch,
    menu: Option<Menu<Deed>>,
    menu_awaited: Option<Awaited>,
    palette: Option<Palette<Choice>>,
    palette_is_for: Purpose,
    panel: Option<Box<Panel>>,
    panel_aside: Option<Box<Panel>>,
    labels: Option<by_letters::Labelling>,
    searcher: Searcher,
    wide: Option<Wide>,
    seeker: Seeker,
    folders: Folders,
    awaited_opens: Vec<AwaitedOpen>,
    pending_told: Vec<ToldOrder>,
    next_open_serial: u64,
    hosts: Vec<String>,
    layouts: Vec<layouts::Layout>,
    message: Option<Message>,
    size_told: Option<Message>,
    size_known: Option<Measured>,
    on_the_taskbar: Option<u8>,

    is_hidden: bool,
    is_focused: bool,
    is_seen: bool,
    is_read_aloud: bool,
    is_stale: bool,
    is_urgent: bool,
    resized_at: Option<Instant>,
    settles_at: Option<Instant>,
    looks_after_at: Option<Instant>,
    measuring: Option<Measuring>,
    voice: Option<Voice>,
    speaks_at: Option<Instant>,
    spoke_at: Option<Instant>,
    failure: Option<crate::error::Error>,
    is_over: bool,
}

pub fn run(house: &Arc<House>, id: WindowId, mut opening: Opening) -> Result<()> {
    let making = opening.making.take().unwrap_or_else(Making::begun);
    let is_measuring = opening.is_measuring;
    let is_carried = opening.hung.is_some();
    let options = Arc::clone(&opening.options);
    let loaded = Loaded::from(&house.places).under(&house.places.config, &options);
    let begins = begins(&opening, loaded.config.as_ref());
    let window = Window::open(
        &house.wire,
        vibeterm_wayland::Opening {
            app_id: opening.app_id.as_deref().unwrap_or(app_id()),
            title: opening.title.as_deref().unwrap_or(NAME),
            token: opening.token.take(),
            hung: opening.hung.take(),
            begins,
        },
    )?;

    if is_measuring && !window.can_tell_the_time() {
        return Err(crate::error::Error::CannotTellTheTime);
    }

    let (herald, news) = Herald::to(window.waker());
    let wanted = Wanted {
        named: loaded
            .config
            .as_ref()
            .and_then(|config| config.window.gpu.clone()),
        compositors: window.main_device(),
    };

    making.go_on_with(window.canvas(), wanted.clone());

    let mut faults = loaded.faults.clone();

    let dress = match Dress::of(loaded, options, &house.fonts, &mut faults) {
        Ok(dress) => dress,

        Err(error) => {
            drop(making);
            return Err(error);
        }
    };
    let worn = Worn { dress, faults };
    let set_by = opening.moved.as_ref().map(|moved| moved.set_by.clone());

    let mut app = App::new(Arc::clone(house), id, opening, worn, window, herald, news);

    if is_measuring {
        app.program = Some(Measuring::what_echoes());
        app.measuring = Some(Measuring::new());
    }

    app.pointer.is_at_the_chrome = is_carried;
    house.move_in(id, app.address());
    app.sync_tabs();

    let moved: Vec<Arc<Shell>> = app
        .open
        .values()
        .map(|open| Arc::clone(&open.shell))
        .collect();

    Shell::move_together(&moved, &app.address(), || {});
    moved
        .iter()
        .for_each(|shell| shell.wear(app.dress.colours()));

    if let Some(set_by) = set_by {
        app.set_the_terminals(moved.iter(), &set_by);
    }

    let artist = Artist {
        canvas: app.window.canvas(),
        fonts: Arc::clone(&house.fonts),
        wanted,
        stage: Arc::clone(&app.stage),
        herald: app.herald.clone(),
        wants_the_time: is_measuring,
    };

    let is_drawn = draw(artist, making);
    let ended = app.go_on();

    app.send_the_guest_away();

    let final_window = (app.has_started && app.dress.config.window.restore && !app.open.is_empty())
        .then(|| app.snapshot())
        .flatten();

    house.close_recorded(id, final_window);
    house.move_out(id);
    app.leave_what_came_late();
    app.stage.end();

    if let Err(error) = &ended {
        app.tell_why_it_ended(error);
    }

    app.hang_everything_up();

    if is_drawn.recv_timeout(LONGEST_FAREWELL).is_err() {
        if house.is_the_last(id) {
            process::exit(0);
        }

        mem::forget(app);
    }

    ended
}

fn begins(opening: &Opening, config: Option<&Config>) -> Begins {
    if let Some(saved) = &opening.restored {
        return match (saved.full_screen, saved.maximized) {
            (true, _) => Begins::FullScreen,
            (false, true) => Begins::Maximized,
            (false, false) => Begins::Ordinary,
        };
    }

    if opening.moved.is_some() {
        return Begins::Ordinary;
    }

    let start = opening
        .start
        .or_else(|| config.map(|config| config.window.start))
        .unwrap_or_default();

    match start {
        Start::Window => Begins::Ordinary,
        Start::Maximized => Begins::Maximized,
        Start::FullScreen => Begins::FullScreen,
    }
}

impl Open {
    fn hang_up(&self) {
        self.shell.hang_up();

        if let Some(temp) = &self.temp_file {
            temp.remove();
        }

        if let Some(waiter) = &self.waited_for_by {
            waiter.hang_up();
        }
    }
}

impl Dress {
    fn of(
        loaded: Loaded,
        options: Arc<Overrides>,
        fonts: &Fonts,
        faults: &mut Vec<String>,
    ) -> Result<Self> {
        let config = loaded.config.unwrap_or_else(|| {
            Settings::parsed_under("", &options)
                .map(|settings| settings.config)
                .unwrap_or_default()
        });
        let is_dark = true;

        let theme = chosen(&config, &loaded.themes, is_dark, faults)?;
        let typeface = typeface_of(&config, fonts, faults)?;

        Ok(Self {
            interface: interface_of(&config, fonts, &typeface, faults),
            typeface,
            wear: Wear::of(&theme),
            bound: config.keys.bound(),
            labels: loaded.labels,
            themes: loaded.themes,
            config,
            held: options.holds(),
            options,
            theme,
            is_dark,
            is_still: false,
            zoom: 1.0,
            tried: None,
            hinting: fonts.hinting(),
        })
    }

    fn hand(&self, scale: f32) -> Hand {
        Hand {
            typeface: self.typeface.clone(),
            interface: Arc::clone(&self.interface),
            lettering: lettering(&self.config.font, self.hinting, self.zoom, scale),
            joins: self.config.font.ligatures,
            scale,
        }
    }

    fn first_size(&self) -> GridSize {
        GridSize {
            columns: self.config.window.columns.cells(),
            rows: self.config.window.lines.cells(),
        }
    }

    fn arranged(&self, has_the_panel: bool) -> Arranged {
        Arranged {
            padding: self.config.window.padding,
            has_marks: self.config.terminal.command_marks,
            has_the_panel,
            tab_strip: self.config.window.tab_strip,
            tabs_at: self.config.window.tabs_at,
        }
    }

    fn motions(&self) -> Motions {
        Motions {
            cursor: self.config.cursor.motion,
            speed: self.config.cursor.speed,
            scrolls: self.config.terminal.smooth_scrolling,
            is_still: self.is_still,
        }
    }

    fn colours(&self) -> Colours {
        Colours {
            foreground: self.theme.foreground,
            background: self.theme.background,
            cursor: self.theme.cursor,
            selection_background: self.theme.selection,
            selection_foreground: None,
            indexed: std::array::from_fn(|index| self.theme.indexed(index as u8)),
        }
    }
}

impl Fading {
    fn share(&self, now: Instant) -> f32 {
        const LASTS: Duration = Duration::from_millis(260);

        let gone = now.saturating_duration_since(self.began).as_secs_f32() / LASTS.as_secs_f32();
        let gone = gone.min(1.0);

        gone * gone * (3.0 - 2.0 * gone)
    }
}

impl App {
    fn new(
        house: Arc<House>,
        id: WindowId,
        opening: Opening,
        worn: Worn,
        window: Window,
        herald: Herald,
        news: Heard,
    ) -> Self {
        let Worn { mut dress, faults } = worn;
        let Opening {
            program,
            folder,
            environment,
            title: fixed_title,
            cells: asked_size,
            moved,
            size,
            waited_for_by,
            restored,
            ..
        } = opening;

        if let Some(moved) = &moved {
            dress.zoom = moved.zoom;
        }

        let extent = Extent {
            width: LEAST_WIDTH,
            height: LEAST_HEIGHT,
            scale: SCALE_ONE,
            states: States::default(),
            can: Can::default(),
            is_see_through: true,
        };
        let hand = dress.hand(extent.factor());
        let measure = interface_measure(&hand);
        let cell = metrics_at(&hand.typeface, hand.lettering).cell;
        let arranged = dress.arranged(false);

        let floating = size.unwrap_or_else(|| {
            Layout::size_for(
                asked_size.unwrap_or_else(|| dress.first_size()),
                tabs_to_begin_with(restored.as_ref()),
                cell,
                &arranged,
                &measure,
            )
        });
        let has_started = moved.is_some();
        let mut open = HashMap::new();

        let tabs = match moved {
            Some(moved) => {
                open.extend(moved.open);
                Tabs::with(moved.tab)
            }

            None => Tabs::with_one(NAME.to_owned()),
        };

        let searcher = Searcher::telling(herald.clone());
        let seeker = Seeker::telling(herald.clone());
        let folders = Folders::telling(herald.clone());

        seeker.ask(Sees::Hosts);
        seeker.ask(Sees::Layouts(house.places.layouts.clone()));
        window.set_least_size(
            LEAST_WIDTH.min(floating.0.max(1)),
            LEAST_HEIGHT.min(floating.1.max(1)),
        );

        let title = fixed_title.clone().unwrap_or_else(|| NAME.to_owned());

        Self {
            layout: Layout::of(
                &extent,
                &tabs,
                &measure,
                cell,
                &arranged,
                extent.chrome_look(),
            ),
            families: owned(house.fonts.monospace_families()),
            interface_families: owned(house.fonts.families()),
            host: rustix::system::uname()
                .nodename()
                .to_string_lossy()
                .into_owned(),
            size_told: None,
            size_known: None,
            on_the_taskbar: None,
            looks_after_at: None,
            panel: None,
            panel_aside: None,
            labels: None,
            searcher,
            wide: None,
            layouts: Vec::new(),
            seeker,
            folders,
            awaited_opens: Vec::new(),
            pending_told: Vec::new(),
            next_open_serial: 0,
            hosts: Vec::new(),
            message: (!faults.is_empty()).then(|| Message::new(&faults.join("\n"), Instant::now())),
            program,
            first_folder: folder,
            environment,
            waited_for_by,
            restored,
            has_started,
            record_dirty: has_started,
            records_at: None,
            carrying: None,
            guest: None,
            guest_at: None,
            landing: None,
            landed: None,
            way_out: WayOut::default(),
            drops_on: None,
            fading: None,
            bells: Bells::default(),
            shut: Vec::new(),
            temp_files: Vec::new(),
            told_the_focus: None,
            house,
            id,
            window,
            stage: Arc::default(),
            herald,
            news,
            dress,
            extent,
            floating,
            asked_size,
            serial: None,
            written: 0,
            measure,
            cell,
            tabs,
            open,
            title,
            fixed_title,
            pointer: Pointer::default(),
            touches: Touches::default(),
            held: Modifiers::NONE,
            swallowed: Vec::new(),
            spent: Vec::new(),
            awaiting: None,
            pressed_in: Vec::new(),
            drawn_hearing: Vec::new(),
            composing: String::new(),
            typed_at: None,
            question: None,
            rename: None,
            search: None,
            searching: None,
            mark_search: marking::MarkSearch::default(),
            search_options: SearchOptions::default(),
            menu: None,
            menu_awaited: None,
            palette: None,
            palette_is_for: Purpose::default(),
            is_hidden: false,
            is_focused: false,
            is_seen: false,
            is_read_aloud: false,
            is_stale: true,
            is_urgent: true,
            resized_at: None,
            settles_at: None,
            measuring: None,
            voice: None,
            speaks_at: None,
            spoke_at: None,
            failure: None,
            is_over: false,
        }
    }

    fn go_on(&mut self) -> Result<()> {
        while !self.is_over {
            let events = self.window.wait(self.next_deadline())?;

            for event in events {
                self.take(event);
            }

            while let Some(news) = self.news.try_recv() {
                self.hear(news);
            }

            self.pass_the_time(Instant::now());

            if self.serial.is_some() && !self.has_started {
                self.has_started = true;
                self.lay_out();

                if let Some(saved) = self.restored.take() {
                    self.restore_the_first(saved)?;
                } else {
                    self.start_the_first()?;
                }

                self.sync_tabs();
                self.flush_pending_told();
            }

            if self.has_started && !self.is_over {
                self.record_later();
            }

            self.stop_waiting_where_one_is_no_more();

            if self.is_stale && self.serial.is_some() && !self.is_over {
                self.redraw();
            }
        }

        self.failure.take().map_or(Ok(()), Err)
    }

    fn leave_what_came_late(&self) {
        for news in self.news.take_all() {
            match news {
                News::CameIn(moved) => {
                    self.open_beside(moved, None);
                }

                News::HandOver { tab, to } => {
                    self.house.tell(to, News::HasGone(tab));
                }

                news => {
                    if let Some(pane) = news.pane() {
                        self.house.pass_on(self.id, pane, news);
                    }
                }
            }
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        [
            self.settles_at,
            self.message.as_ref().map(|message| message.until),
            self.size_told.as_ref().map(|told| told.until),
            self.looks_after_at,
            self.fading
                .as_ref()
                .map(|_| Instant::now() + A_FRAME_OF_A_FADE),
            self.pointer.scrolls_at,
            self.pointer.steps_at,
            self.menu_awaited.as_ref().map(|awaited| awaited.until),
            self.awaited_opens.iter().map(|awaited| awaited.until).min(),
            self.touches.next_deadline(),
            self.first_to_go(),
            self.measuring.as_ref().map(Measuring::next_at),
            self.speaks_at,
            self.records_at,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn pass_the_time(&mut self, now: Instant) {
        if self.fading.is_some() {
            self.is_stale = true;
        }

        if self.settles_at.is_some_and(|settles| settles <= now) {
            self.settles_at = None;
            self.fit_the_shells();
        }

        for message in [&mut self.message, &mut self.size_told] {
            if message.as_ref().is_some_and(|message| message.until <= now) {
                *message = None;
                self.is_stale = true;
            }
        }

        self.let_go_of_what_is_shut(now);
        self.look_after_the_programs(now);
        self.record_when_due(now);
        self.scroll_while_selecting(now);
        self.step_while_held(now);
        self.open_the_menu_when_due(now);
        self.open_when_due(now);
        self.hold_touch(now);
        self.type_to_measure(now);
        self.speak(now);
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Configured(configured) => self.take_size(configured),
            Event::Scaled(scale) => self.take_scale(scale),
            Event::CloseAsked => self.ask_to_close_the_window(),

            Event::Seen => {
                self.stage.seen();
                self.house.learn_the_fonts();
                self.is_seen = true;

                if self.is_read_aloud {
                    self.find_a_voice();
                }
            }

            Event::Presented { nanoseconds } => self.take_presented(nanoseconds),
            Event::Focused(is_focused) => self.take_focus(is_focused),

            Event::Key(event) => {
                if let Some(awaited) = self
                    .awaited_opens
                    .iter_mut()
                    .rev()
                    .find(|awaited| !matches!(awaited.kind, OpenKind::Window))
                {
                    awaited.held.push(HeldInput::Key(event));
                } else {
                    self.take_key(&event);
                }
            }

            Event::Held(held) => self.take_held(held),
            Event::Pointer(pointed) => self.take_pointer(pointed),
            Event::Touch(touched) => self.take_touch(touched),
            Event::Composing { text } => self.take_composing(text),

            Event::Committed { text } => {
                if let Some(awaited) = self
                    .awaited_opens
                    .iter_mut()
                    .rev()
                    .find(|awaited| !matches!(awaited.kind, OpenKind::Window))
                {
                    awaited.held.push(HeldInput::Text(text));
                } else {
                    self.take_text(&text);
                }
            }

            Event::Arrived(arrived) => self.take_arrived(arrived),
            Event::Carried(carried) => self.take_carried(carried),
            Event::Dragged(dragged) => self.take_dragged(dragged),
            Event::Offered { at } => self.show_where_it_drops(at),
        }
    }

    fn take_size(&mut self, configured: Configured) {
        let before = (
            self.floating,
            self.extent.states.is_maximized,
            self.extent.states.is_full_screen,
        );
        let extent = Extent {
            states: configured.states,
            can: configured.can,
            width: configured.width.unwrap_or(self.floating.0).max(1),
            height: configured.height.unwrap_or(self.floating.1).max(1),
            ..self.extent
        };

        if extent.is_floating() {
            self.floating = (extent.width, extent.height);
        }

        self.extent = extent;
        self.serial = Some(configured.serial);
        self.is_stale = true;
        self.is_urgent = true;

        if before
            != (
                self.floating,
                self.extent.states.is_maximized,
                self.extent.states.is_full_screen,
            )
        {
            self.record_dirty = true;
        }
    }

    fn take_scale(&mut self, scale: u32) {
        if scale != self.extent.scale {
            self.extent.scale = scale;
            self.write_anew();

            if self.serial.is_none() && !self.has_started {
                let first = self.asked_size.unwrap_or_else(|| self.dress.first_size());
                let arranged = self.dress.arranged(false);

                let tabs = tabs_to_begin_with(self.restored.as_ref());

                self.floating = Layout::size_for(first, tabs, self.cell, &arranged, &self.measure);
            }
        }
    }

    fn take_focus(&mut self, is_focused: bool) {
        self.is_focused = is_focused;
        self.is_stale = true;

        if let Some(voice) = &mut self.voice {
            voice.focus(is_focused);
        }

        if !is_focused {
            self.swallowed.clear();
            self.spent.clear();
            self.stop_waiting();
            self.pressed_in.clear();
            self.let_go_of_what_is_held();
            self.leave_the_menu();
        }

        if is_focused {
            let focused = self.tabs.focused().id;

            self.tabs.focus(focused);
            self.house.focused_window(self.id);
        }

        self.tell_the_focus();
    }

    fn take_arrived(&mut self, arrived: Arrived) {
        match arrived.from {
            Source::Pasted(_) => self.paste(&arrived.text),

            Source::Dropped { x, y } => {
                self.focus_what_is_under(f64::from(x), f64::from(y));

                if !self.ask_to_send(arrived.files) {
                    self.paste_into_one(self.focused_pane(), &arrived.text);
                }
            }
        }
    }

    fn hear(&mut self, news: News) {
        if let Some(pane) = news.pane()
            && !self.open.contains_key(&pane)
        {
            if self.is_shut(pane) {
                self.hear_of_what_is_shut(pane, news);
            } else {
                self.house.pass_on(self.id, pane, news);
            }

            return;
        }

        match news {
            News::HandOver { tab, to } => self.is_asked_for(tab, to),
            News::CameIn(moved) => self.welcome(*moved),

            News::IsHidden(is_hidden) => {
                self.is_hidden = is_hidden && self.is_carried_whole();
                self.is_stale = true;
            }

            News::IsHeard(is_heard) => self.hear_who_listens(is_heard),
            News::HasChanged => self.speak_before_long(),
            News::AskedFor(id) => self.do_what_was_asked_aloud(id),
            News::HandedOver { at } => self.take_handed_over(at),

            News::HasGone(tab) => {
                if self.is_a_guest(tab) {
                    self.landed = None;
                    self.send_the_guest_away();
                }
            }

            News::Said { pane, event } => self.hear_a_program(pane, event),
            News::Ended { pane, code } => self.take_an_end(pane, code),
            News::Asks { pane, asked } => self.take_a_secrets_prompt(pane, asked),

            News::HidesInput(pane) => {
                self.show_a_transfer_that_asks(pane);

                if self.tabs.focused().is_typing_in_all()
                    && self.tabs.focused().pane(pane).is_some()
                {
                    self.is_stale = true;
                }
            }

            News::FolderChanged { pane } => self.ask_for_a_folder(pane),

            News::FolderFound { pane } => {
                self.name_again(pane);
                self.record_dirty = true;
            }

            News::FolderForOpen { serial, folder } => self.take_folder_for_open(serial, folder),

            News::IsOn { pane, host } => self.take_a_host(pane, host),

            News::Found {
                pane,
                serial,
                found,
            } => self.take_what_was_searched(pane, serial, found),
            News::FoundEverywhere(found) => self.take_what_is_found_everywhere(*found),
            News::Sought(sought) => self.take_what_is_sought(*sought),
            News::Scrollback(ready) => self.take_scrollback(*ready),
            News::Saved(loaded) => self.take_settings(*loaded),
            News::Pressed(pressed) => self.go_to_a_notice(pressed),
            News::NoticeClosed(closed) => self.tell_of_a_closed_notice(closed),

            News::IsDark(is_dark) => {
                self.dress.is_dark = is_dark;
                self.wear_the_theme();
            }

            News::IsStill(is_still) => {
                self.dress.is_still = is_still;
                self.is_stale = true;
            }

            News::IsReadAloud(is_read_aloud) => {
                self.is_read_aloud = is_read_aloud;

                if is_read_aloud && self.is_seen {
                    self.find_a_voice();
                }
            }

            News::IsOpaque => {
                self.extent.is_see_through = false;
                self.is_stale = true;
                self.is_urgent = true;
            }

            News::CannotDraw(error) => {
                self.failure = Some(error);
                self.is_over = true;
            }

            News::Told(order) => self.take_told(*order),
        }
    }

    fn address(&self) -> Address {
        Address {
            herald: self.herald.clone(),
            stage: Arc::clone(&self.stage),
        }
    }

    fn hear_a_program(&mut self, pane: PaneId, event: Said) {
        match event {
            Said::Titled(title) => {
                self.name(pane, title);
                self.record_dirty = true;
            }

            Said::Rang => {
                self.ring_the_bell(pane);
                self.call_for_a_look(pane);
            }

            Said::Progressed(progress) => self.take_progress(pane, progress),
            Said::StatusChanged(status) => self.take_status(pane, status.as_ref()),

            Said::CommandEnded { line, took, code } => {
                self.take_a_commands_end(pane, line, took, code);
                self.record_dirty = true;
            }

            Said::Notified(notification) => {
                use vibeterm_vt::Occasion;

                let is_looked_at = self.is_looked_at(pane);

                if is_looked_at && notification.occasion != Occasion::Always {
                    return;
                }

                let title = if notification.title.is_empty() {
                    self.title_of(pane)
                } else {
                    notification.title
                };

                self.house.desktop.show(Notice {
                    pane,
                    id: notification.id,
                    title,
                    body: notification.body,
                    urgency: notification.urgency,
                    is_reported: notification.is_reported_when_pressed,
                    is_closed_reported: notification.is_reported_when_closed,
                    is_waited_for: false,
                });
                self.noticed(pane);
                self.call_for_a_look(pane);
            }

            Said::NotificationClosed { id } => self.house.desktop.close(pane, id),

            Said::Copied { to, text } => {
                let to = match to {
                    vibeterm_vt::Clipboard::Clipboard => Clipboard::Clipboard,
                    vibeterm_vt::Clipboard::Primary => Clipboard::Primary,
                };

                self.window.copy(to, &text);
            }

            Said::Pointed(named) => {
                if let Some(open) = self.open.get_mut(&pane) {
                    open.pointer = named.map(PointerShape::from);
                    self.point();
                }
            }
        }
    }

    fn is_looked_at(&self, pane: PaneId) -> bool {
        self.is_focused && self.tabs.focused().is_shown(pane)
    }

    fn ring_the_bell(&mut self, pane: PaneId) {
        let now = Instant::now();
        let ways = Ways::of(self.dress.config.terminal.bell, self.window.can_ring());
        let is_seen = self.panel.is_none() && self.tabs.focused().is_shown(pane);

        if ways.sounds && self.bells.sound(now) {
            self.window.ring();
        }

        if ways.flashes && is_seen && self.bells.flash(pane, now) {
            self.is_stale = true;
        }
    }

    fn call_for_a_look(&mut self, pane: PaneId) {
        self.mark(pane, Mark::Called);
    }

    fn mark(&mut self, pane: PaneId, mark: Mark) {
        if self.is_looked_at(pane) {
            return;
        }

        if let Some(pane) = self.tabs.pane_mut(pane) {
            pane.mark = pane.mark.or(Some(mark));
            self.is_stale = true;
        }

        if !self.is_focused {
            self.window.ask_for_attention();
        }
    }

    fn go_to_a_notice(&mut self, pressed: Pressed) {
        self.leave_the_settings();
        self.focus_pane(pressed.pane);

        if let Some(token) = pressed.token {
            self.window.come_forward(token);
        }

        if pressed.is_reported
            && let Some(Open { shell, .. }) = self.open.get(&pressed.pane)
        {
            shell.write(pressed_reply(pressed.id.as_deref()).as_bytes());
        }
    }

    fn tell_of_a_closed_notice(&self, closed: NoticeClosed) {
        if let Some(Open { shell, .. }) = self.open.get(&closed.pane) {
            shell.write(closed_reply(closed.id.as_deref()).as_bytes());
        }
    }

    fn say(&mut self, text: &str) {
        self.message = Some(Message::new(text, Instant::now()));
        self.is_stale = true;
    }

    fn say_briefly(&mut self, text: &str) {
        self.message = Some(Message::brief(text, Instant::now()));
        self.is_stale = true;
    }

    fn say_what_failed(&mut self, error: &dyn std::error::Error) {
        self.say(&in_a_line(error));
    }

    fn write_anew(&mut self) {
        let scale = self.extent.factor();

        let hand = self.dress.hand(scale);

        self.measure = interface_measure(&hand);
        self.cell = metrics_at(&hand.typeface, hand.lettering).cell;
        self.written += 1;
        self.is_stale = true;
        self.is_urgent = true;
    }

    fn lay_out(&mut self) {
        self.layout = Layout::of(
            &self.extent,
            &self.tabs,
            &self.measure,
            self.cell,
            &self.dress.arranged(self.panel.is_some()),
            self.chrome_look(),
        );
        self.hold_what_is_pulled();
    }

    fn fit_the_shells(&mut self) {
        let cell = self.layout.cell;

        for place in &self.layout.places {
            if let Some(open) = self.open.get(&place.pane) {
                open.shell.resize(place.grid, cell);
            }
        }
    }

    fn fit_when_settled(&mut self) {
        let is_fit = self.layout.places.iter().all(|place| {
            self.open.get(&place.pane).is_none_or(|open| {
                let terminal = open.shell.terminal();

                terminal.size() == place.grid && terminal.cell() == self.layout.cell
            })
        });

        if is_fit {
            self.settles_at = None;
            return;
        }

        let now = Instant::now();
        let was_still = self
            .resized_at
            .is_none_or(|resized| now - resized > 2 * SETTLES_IN);

        self.resized_at = Some(now);

        if was_still {
            self.fit_the_shells();
        } else {
            self.settles_at = Some(now + SETTLES_IN);
        }
    }

    fn redraw(&mut self) {
        self.lay_out();
        self.tell_the_size();
        self.fit_when_settled();
        self.tell_the_title();
        self.point();

        let extent = self.extent;
        let radius = extent.radius();

        let is_see_through =
            extent.is_see_through && self.dress.config.window.opacity.of_one() < 1.0;
        let is_opaque = !extent.is_see_through || radius == 0.0 && !is_see_through;
        let blur_radius =
            (self.dress.config.window.blur && is_see_through).then(|| extent.logical_radius());

        let now = Instant::now();

        self.drawn_hearing = if self.tabs.focused().is_typing_in_all() {
            self.panes_that_hear()
        } else {
            Vec::new()
        };

        if self.tabs.focused().is_typing_in_all() && self.looks_after_at.is_none() {
            self.looks_after_at = Some(now + Duration::from_secs(1));
        }

        self.fading.take_if(|fading| fading.share(now) >= 1.0);

        let fade = self.fading.as_ref().map(|fading| Fade {
            from: Arc::clone(&fading.colours),
            share: fading.share(now),
        });

        let (shapes, typed_at) = self.shapes(now);

        self.typed_at = typed_at;
        self.place_composing();

        let frame = Frame {
            size: extent.whole(),
            shown: Shown {
                serial: self.serial,
                width: extent.width,
                height: extent.height,
                margins: extent.margins(),
                grip: extent.grip(),
                scale: extent.scale,
                is_opaque: is_opaque && extent.margins().is_empty(),
                blur_radius,
            },
            window: extent.window(),
            is_hidden: self.is_hidden,
            radius,
            shadow: extent.shadow(),
            opacity: self.dress.config.window.opacity.of_one(),
            wear: self.worn(now),
            measure: self.measure.clone(),
            writing: Writing {
                serial: self.written,
                hand: self.dress.hand(extent.factor()),
            },
            screens: self.on_screen(),
            tiles: self.tiles(),
            fade,
            is_focused: self.is_focused
                && self.question.is_none()
                && self.rename.is_none()
                && self.palette.is_none()
                && self.menu.is_none()
                && !self.panel.is_some(),
            motions: self.dress.motions(),
            shapes,
        };

        self.stage.show(frame, self.is_urgent);
        self.is_stale = false;
        self.is_urgent = false;
    }

    fn chrome_look(&self) -> ChromeLook {
        ChromeLook {
            has_the_settings: self.panel.is_some() || self.panel_aside.is_some(),
            is_in_the_settings: self.panel.is_some(),
            has_cards: self.has_cards(),
            style: self.dress.config.window.tabs,
            tells_hosts: self.dress.config.window.host_colours,
            tells_progress: self.dress.config.terminal.progress_bar,
            ..self.extent.chrome_look()
        }
    }

    fn scrollbar(&self, place: &Place) -> Scrollbar {
        let padding = self.measure.of(f32::from(self.dress.config.window.padding));

        let corner = if self.layout.has_cards() {
            self.measure.of(CARD_RADIUS / 2.0)
        } else {
            0.0
        };
        let within = Rect {
            height: (place.body.height - corner).max(1.0),
            ..place.body
        };
        let mut scrollbar = Scrollbar::of(place.pane, within, padding, &self.measure);

        scrollbar.shown = self.dress.config.terminal.scrollbar;
        scrollbar.is_pointed = self.pointer.is_at_the_scrollbar && self.aimed() == place.pane;
        scrollbar
    }

    fn reading(&self, place: &Place) -> Reading {
        let terminal = &self.dress.config.terminal;

        Reading {
            pane: place.pane,
            within: place.body,
            under: self.in_the_corner(),
            shows_the_command: terminal.command_in_sight,
            counts_new_lines: terminal.new_lines,
            at_work: self
                .tabs
                .pane(place.pane)
                .filter(|_| terminal.progress_bar)
                .and_then(Pane::on_a_pill),
            pointed: self
                .pointer
                .over_what_is_read
                .filter(|_| self.aimed() == place.pane),
        }
    }

    fn search_card(&self) -> Option<Rect> {
        self.search
            .as_ref()
            .map(|search| search.card(&self.layout.room, &self.measure))
    }

    fn in_the_corner(&self) -> Option<Rect> {
        let under = self.search_card();
        let card = |message: &Message| message.card(&self.layout.room, under, &self.measure);

        self.told_the_strokes()
            .as_ref()
            .or(self.message.as_ref())
            .map(card)
            .or_else(|| self.is_marking().then(|| card(&marking::told_the_keys())))
            .or(under)
    }

    fn on_screen(&self) -> Vec<OnScreen> {
        if self.panel.is_some() {
            return Vec::new();
        }

        self.layout
            .places
            .iter()
            .filter_map(|place| self.pane_on_screen(place))
            .collect()
    }

    fn pane_on_screen(&self, place: &Place) -> Option<OnScreen> {
        let window = self.extent.window();
        let terminal = &self.dress.config.terminal;
        let has_the_keys = place.pane == self.focused_pane();

        Some(OnScreen {
            shell: Arc::clone(&self.open.get(&place.pane)?.shell),
            on: place.cells.moved(window.x, window.y),
            within: place.body.moved(window.x, window.y),
            has_the_keys,
            flash: self.bells.flash_of(place.pane),
            scrollbar: self.scrollbar(place),
            reading: self.reading(place),
            production: self.is_production(place.pane).map(|_| {
                production_line(
                    place.body,
                    self.layout.margin,
                    self.layout.has_cards(),
                    &self.measure,
                )
            }),
            marks: terminal.command_marks.then_some(Marks {
                margin: self.layout.margin,
            }),
            composing: if has_the_keys && !self.is_typing_in_the_interface() {
                self.composing.clone()
            } else {
                String::new()
            },
            pointed: self
                .pointer
                .link
                .as_ref()
                .filter(|_| self.aimed() == place.pane)
                .map(|thing| thing.link.clone())
                .or_else(|| self.links_labelled(place.pane)),
            cells: place.cells,
            labels: self.labels_on(place.pane),
            secret: self
                .open
                .get(&place.pane)
                .and_then(|open| open.secret.clone())
                .filter(|_| terminal.password_prompt),
        })
    }

    fn worn(&self, now: Instant) -> Wear {
        let mut wear = self.dress.wear;

        if self.dress.config.window.opacity.of_one() < 1.0 {
            wear.floor = wear.ground;
        }

        self.fading.as_ref().map_or(wear, |fading| {
            fading.wear.on_the_way_to(&wear, fading.share(now))
        })
    }

    fn tiles(&self) -> Tiles {
        let tab = self.tabs.focused();

        if self.panel.is_some() {
            return Tiles {
                seen: Seen::Settings,
                panes: Vec::new(),
                filler: None,
                pulled: None,
                has_cards: false,
                is_held: false,
            };
        }

        let panes = &self.layout.parted.panes;
        let landed = self.as_if_landed();
        let place_of = |pane: PaneId, laid: Rect| {
            landed
                .iter()
                .flat_map(|landed| &landed.parted.panes)
                .find(|(landed, _)| *landed == pane)
                .map_or(laid, |(_, rect)| *rect)
        };

        let is_together = tab.is_typing_in_all();
        let dim_of = |pane: PaneId| {
            let has_the_keys = pane == self.focused_pane() || self.drawn_hearing.contains(&pane);

            if has_the_keys {
                0.0
            } else {
                self.dress.config.window.dim_panes.share()
            }
        };

        Tiles {
            seen: Seen::Tab(tab.id, self.tabs.focused_place()),
            panes: panes
                .iter()
                .map(|(pane, laid)| Tiled {
                    pane: *pane,
                    laid: *laid,
                    to: place_of(*pane, *laid),
                    is_lit: self.is_focused && *pane == self.focused_pane(),
                    is_together: is_together && self.drawn_hearing.contains(pane),
                    dim: dim_of(*pane),
                })
                .collect(),
            filler: tab.is_filled_by_one.then(|| tab.focused()),
            pulled: self.pointer.pulled_pane().map(|pull| pull.pane),
            has_cards: self.has_cards(),
            is_held: self.pointer.is_pulling_a_divider(),
        }
    }

    fn shapes(&self, now: Instant) -> (Vec<vibeterm_ui::Shape>, Option<Rect>) {
        let wear = self.worn(now);
        let mut sketch = Sketch {
            composing: &self.composing,
            ..Sketch::new(&wear, &self.measure)
        };
        let chrome = self.layout.chrome.as_ref();
        let room = self.layout.room;

        if self.panel.is_none() {
            let landed = self.as_if_landed();
            let moves_there_itself = landed.is_some() && self.pointer.pulled_pane().is_some();
            let lands_on = landed.map(|landed| landed.at).or_else(|| self.lands_on());

            self.panes_drawn().draw(&mut sketch);

            if let Some(rect) = lands_on.filter(|_| !moves_there_itself) {
                Landing::draw(rect, &mut sketch);
            }
        }

        if let Some(chrome) = chrome {
            chrome.draw(
                &self.tabs,
                self.pointer.over_the_chrome,
                self.chrome_look(),
                &mut sketch,
            );
        }

        if let Some(panel) = &self.panel {
            panel.draw(&self.around(), &mut sketch);
        }

        if let Some(search) = &self.search {
            search.draw(&room, &mut sketch);
        }

        let searched = self.search_card();

        let struck = self.told_the_strokes();
        let told = struck
            .as_ref()
            .or(self.message.as_ref())
            .or(self.size_told.as_ref());

        if let Some(message) = told {
            message.draw(&room, searched, &mut sketch);
        }

        if self.message.is_none()
            && let Some(address) = self.address_pointed_at()
        {
            Message::new(address, Instant::now()).draw_at_the_foot(&room, &mut sketch);
        }

        if self.message.is_none() && struck.is_none() && self.is_marking() {
            marking::told_the_keys().draw(&room, searched, &mut sketch);
        }

        if let Some(palette) = &self.palette {
            palette.draw(&self.room_of_the_palette(), &mut sketch);
        }

        if let Some(menu) = &self.menu {
            menu.draw(self.layout.room.window, &mut sketch);
        }

        if let Some(rename) = &self.rename {
            rename.draw(&self.room_to_rename_in(rename.tab), &mut sketch);
        }

        if let Some(question) = &self.question {
            question.draw(&self.room_to_ask_in(), &mut sketch);
        }

        if let Some(pull) = self.pointer.pulled_pane() {
            draw_what_is_pulled(
                &self.title_of(pull.pane),
                (self.pointer.x, self.pointer.y),
                self.layout.window,
                &mut sketch,
            );
        }

        (sketch.shapes, sketch.typed_at)
    }

    fn room_to_ask_in(&self) -> Room {
        let about = match self.question.as_ref().map(|question| &question.means) {
            Some(Asking::Close(Closing::Tab(tab))) => Some(*tab),
            Some(Asking::Paste { tab, .. }) => Some(*tab),
            Some(Asking::Connect(_) | Asking::Send(..)) => Some(self.tabs.focused().id),
            _ => None,
        };

        self.layout
            .room
            .hung_from(self.layout.chrome.as_ref(), about)
    }

    fn room_to_rename_in(&self, tab: TabId) -> Room {
        self.layout
            .room
            .hung_from(self.layout.chrome.as_ref(), Some(tab))
    }

    fn tell_the_size(&mut self) {
        let Some(Place { grid, .. }) = self.layout.place_of(self.focused_pane()).copied() else {
            return;
        };
        let now = Measured {
            grid,
            cell: self.cell,
            window: (self.extent.width, self.extent.height),
        };

        let is_news = self.size_known.replace(now).is_some_and(|known| {
            known.grid != grid && (known.window, known.cell) != (now.window, now.cell)
        });

        if self.open.is_empty() || !is_news {
            return;
        }

        self.size_told = Some(Message::brief(
            &format!("{} × {}", grid.columns, grid.rows),
            Instant::now(),
        ));
    }

    fn tell_the_title(&mut self) {
        if self.fixed_title.is_some() {
            return;
        }

        let title = self.tabs.focused().title();

        if title != self.title {
            title.clone_into(&mut self.title);
            self.window.set_title(title);
        }
    }

    fn shell(&self) -> Option<Arc<Shell>> {
        self.open
            .get(&self.focused_pane())
            .map(|open| Arc::clone(&open.shell))
    }
}

fn tabs_to_begin_with(restored: Option<&SavedWindow>) -> usize {
    restored.map_or(1, |saved| saved.tabs.len())
}

pub fn lettering(
    font: &vibeterm_config::Font,
    of_the_desktop: Hinting,
    zoom: f32,
    scale: f32,
) -> Lettering {
    let spaced =
        |spacing: vibeterm_config::Spacing| (f32::from(spacing.pixels()) * scale).round() as i32;

    Lettering {
        pixels: pixels_of(font.size.points() * zoom, scale),
        hinting: match font.hinting {
            vibeterm_config::Hinting::Desktop => of_the_desktop,
            vibeterm_config::Hinting::None => Hinting::None,
            vibeterm_config::Hinting::Slight => Hinting::Slight,
            vibeterm_config::Hinting::Full => Hinting::Full,
            vibeterm_config::Hinting::Strong => Hinting::Strong,
        },
        letter_spacing: spaced(font.letter_spacing),
        line_spacing: spaced(font.line_spacing),
    }
}

fn typeface_of(config: &Config, fonts: &Fonts, faults: &mut Vec<String>) -> Result<Typeface> {
    let font = &config.font;
    let styles = Styles {
        bold: font.bold.clone(),
        italic: font.italic.clone(),
        bold_italic: font.bold_italic.clone(),
        weights: Weights {
            plain: font.weight.weight(),
            bold: font.bold_weight.weight(),
        },
    };

    let missing = styles
        .families()
        .chain(font.fallback.as_slice().iter().map(String::as_str))
        .filter(|family| !fonts.has(family));

    faults.extend(missing.map(|family| {
        in_a_line(&vibeterm_font::Error::FamilyMissing {
            family: family.to_owned(),
        })
    }));

    let chosen = font.family.as_ref().and_then(|family| {
        fonts
            .family_in(family, &styles)
            .map_err(|error| faults.push(in_a_line(&error)))
            .ok()
    });
    let typeface = match chosen {
        Some(typeface) => typeface,
        None => fonts.monospace_in(&styles)?,
    };

    Ok(typeface
        .falling_back_on(font.fallback.as_slice())
        .with_features(font.features.as_slice()))
}

pub fn interface_of(
    config: &Config,
    fonts: &Fonts,
    typeface: &Typeface,
    faults: &mut Vec<String>,
) -> Arc<Prose> {
    let wanted = config.font.interface.as_ref().and_then(|family| {
        fonts
            .family(family)
            .map_err(|error| faults.push(in_a_line(&error)))
            .ok()
    });
    let found = wanted
        .or_else(|| fonts.interface())
        .unwrap_or_else(|| typeface.clone());

    Arc::new(Prose::new(found))
}

fn owned(names: Vec<&str>) -> Vec<String> {
    names.into_iter().map(str::to_owned).collect()
}

fn chosen(
    config: &Config,
    themes: &[(String, Theme)],
    is_dark: bool,
    faults: &mut Vec<String>,
) -> Result<Theme> {
    let named = |wanted: &str| {
        themes
            .iter()
            .find(|(name, _)| name == wanted)
            .map(|(_, theme)| theme.clone())
    };
    let wanted = config.theme.named(is_dark);

    if let Some(theme) = named(wanted) {
        return Ok(theme);
    }

    faults.push(in_a_line(&vibeterm_theme::Error::Unknown {
        name: wanted.to_owned(),
    }));

    named(vibeterm_theme::DEFAULT).ok_or_else(|| {
        vibeterm_theme::Error::Unknown {
            name: vibeterm_theme::DEFAULT.to_owned(),
        }
        .into()
    })
}

fn pressed_reply(id: Option<&str>) -> String {
    let id = id.filter(|id| !id.is_empty()).unwrap_or("0");

    format!("\x1b]99;i={id};\x1b\\")
}

fn closed_reply(id: Option<&str>) -> String {
    let id = id.filter(|id| !id.is_empty()).unwrap_or("0");

    format!("\x1b]99;i={id}:p=close;\x1b\\")
}

#[cfg(test)]
mod tests {
    use vibeterm_config::{Config, Start};
    use vibeterm_ui::{Pane, Tab};
    use vibeterm_wayland::Begins;

    use super::{Moved, begins, closed_reply, pressed_reply};
    use crate::{house::Opening, record::SavedWindow};

    #[test]
    fn a_new_window_begins_as_said_but_a_restored_one_as_it_was_and_a_torn_off_one_ordinary() {
        let mut config = Config::default();

        config.window.start = Start::Maximized;

        let asked = |start| Opening {
            start,
            ..Opening::default()
        };
        let restored = |maximized, full_screen| Opening {
            start: Some(Start::FullScreen),
            restored: Some(SavedWindow {
                columns: 80,
                rows: 24,
                maximized,
                full_screen,
                focused: 0,
                tabs: Vec::new(),
            }),
            ..Opening::default()
        };
        let torn_off = Opening {
            moved: Some(Box::new(Moved::empty(Tab::of(Pane::new(String::new()))))),
            ..Opening::default()
        };
        let began = |opening: Opening| begins(&opening, Some(&config));

        assert_eq!(began(asked(None)), Begins::Maximized);
        assert_eq!(began(asked(Some(Start::FullScreen))), Begins::FullScreen);
        assert_eq!(began(asked(Some(Start::Window))), Begins::Ordinary);
        assert_eq!(begins(&asked(None), None), Begins::Ordinary);
        assert_eq!(began(restored(false, false)), Begins::Ordinary);
        assert_eq!(began(restored(true, false)), Begins::Maximized);
        assert_eq!(began(restored(true, true)), Begins::FullScreen);
        assert_eq!(began(torn_off), Begins::Ordinary);
    }

    #[test]
    fn a_closed_notice_is_told_back_with_its_id_or_zero() {
        assert_eq!(
            closed_reply(Some("job-1")),
            "\x1b]99;i=job-1:p=close;\x1b\\"
        );
        assert_eq!(closed_reply(None), "\x1b]99;i=0:p=close;\x1b\\");
        assert_eq!(closed_reply(Some("")), "\x1b]99;i=0:p=close;\x1b\\");
        assert_eq!(pressed_reply(Some("job-1")), "\x1b]99;i=job-1;\x1b\\");
        assert_eq!(pressed_reply(None), "\x1b]99;i=0;\x1b\\");
    }
}
