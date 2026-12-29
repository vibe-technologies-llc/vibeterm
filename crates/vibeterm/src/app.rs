mod keyboard;
mod measuring;
mod pointer;
mod settings;
mod tabs;
mod watched;

use std::{
    collections::HashMap,
    env,
    path::PathBuf,
    process,
    sync::{
        Arc,
        mpsc::{Receiver, channel},
    },
    thread,
    time::{Duration, Instant},
};

use measuring::Measuring;
use pointer::Pointer;
use vibeterm_config::{Action, Chord, Config, Design};
use vibeterm_core::{CellSize, GridSize, Key, Modifiers};
use vibeterm_font::{Fonts, Hinting, Lettering, Prose, Typeface};
use vibeterm_pty::Program;
use vibeterm_render::{Hand, Marks, interface_measure, metrics_at};
use vibeterm_theme::Theme;
use vibeterm_ui::{
    ChromeLook, Cover, Mark, Measure, Message, Panel, Question, Room, Scrollbar, Search, Sketch,
    TabId, Tabs, Track, Wear, Working,
};
use vibeterm_vk::{Instance, Wanted};
use vibeterm_vt::{Colours, Event as Said};
use vibeterm_wayland::{
    Arrived, Can, Clipboard, Configured, Event, PointerShape, SCALE_ONE, Shown, Source, States,
    Window,
};
use watched::Watched;

use crate::{
    APP_ID,
    cli::Arguments,
    desktop::{Desktop, Notice},
    doctor::PIXELS_A_POINT,
    drawing::{Artist, draw},
    error::Result,
    layout::{Arranged, Extent, Layout},
    loaded::{Loaded, in_a_line},
    motion::Motions,
    news::{Herald, News, Pressed},
    places::Places,
    shell::Shell,
    stage::{Frame, OnScreen, Stage, Writing},
    watching,
};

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asking {
    CloseTab(TabId),
    CloseWindow,
}

struct Dress {
    config: Config,
    themes: Vec<(String, Theme)>,
    theme: Theme,
    wear: Wear,
    typeface: Typeface,
    interface: Arc<Prose>,
    bound: Vec<(Chord, Action)>,
    is_dark: bool,
    is_still: bool,
    zoom: f32,
    tried: Option<String>,
    hinting: Hinting,
}

struct App {
    window: Window,
    stage: Arc<Stage>,
    herald: Herald,
    news: Receiver<News>,
    desktop: Desktop,
    places: Places,
    host: String,
    fonts: Arc<Fonts>,
    families: Vec<String>,
    interface_families: Vec<String>,
    dress: Dress,
    program: Option<Program>,
    first_folder: Option<PathBuf>,

    extent: Extent,
    floating: (u32, u32),
    serial: Option<u32>,
    written: u64,
    measure: Measure,
    cell: CellSize,
    layout: Layout,

    tabs: Tabs,
    open: HashMap<TabId, Open>,
    title: String,

    pointer: Pointer,
    held: Modifiers,
    swallowed: Vec<Key>,
    composing: String,
    question: Option<Question<Asking>>,
    search: Option<Search>,
    panel: Option<Box<Panel>>,
    message: Option<Message>,
    size_told: Option<Message>,
    size_known: Option<Measured>,
    on_the_taskbar: Option<u8>,

    is_focused: bool,
    is_stale: bool,
    is_urgent: bool,
    resized_at: Option<Instant>,
    settles_at: Option<Instant>,
    looks_after_at: Option<Instant>,
    ticks_at: Option<Instant>,
    measuring: Option<Measuring>,
    failure: Option<crate::error::Error>,
    is_over: bool,
}

pub fn run(arguments: Arguments, places: Places, is_measuring: bool) -> Result<()> {
    let (opened, instance) = channel();
    let finding = thread::spawn(Fonts::installed);

    thread::spawn(move || {
        let _ = opened.send(Instance::open());
    });

    let loaded = Loaded::from(&places);
    let window = Window::open(APP_ID, NAME, env::var("XDG_ACTIVATION_TOKEN").ok())?;
    let fonts = Arc::new(finding.join().unwrap_or_default());
    let (herald, news) = Herald::to(window.waker());

    let warmed = Arc::clone(&fonts);

    thread::spawn(move || warmed.learn_what_each_covers());

    let mut app = App::new(arguments, places, loaded, window, fonts, herald, news)?;

    if is_measuring {
        if !app.window.can_tell_the_time() {
            return Err(crate::error::Error::CannotTellTheTime);
        }

        app.program = Some(Measuring::what_echoes());
        app.measuring = Some(Measuring::new());
    }

    let artist = Artist {
        canvas: app.window.canvas(),
        fonts: Arc::clone(&app.fonts),
        wanted: Wanted {
            named: app.dress.config.window.gpu.clone(),
            compositors: app.window.main_device(),
        },
        stage: Arc::clone(&app.stage),
        herald: app.herald.clone(),
        wants_the_time: is_measuring,
    };

    watching::tell_of_changes(app.places.clone(), app.herald.clone());

    let is_drawn = draw(artist, instance);
    let ended = app.go_on();

    app.stage.end();
    app.open.values().for_each(|open| open.shell.hang_up());

    if is_drawn.recv_timeout(LONGEST_FAREWELL).is_err() {
        process::exit(0);
    }

    ended
}

impl Dress {
    fn of(loaded: Loaded, fonts: &Fonts, faults: &mut Vec<String>) -> Result<Self> {
        let config = loaded.config.unwrap_or_default();
        let is_dark = true;

        let theme = chosen(&config, &loaded.themes, is_dark, faults)?;
        let typeface = typeface_of(&config, fonts, faults)?;

        Ok(Self {
            interface: interface_of(&config, fonts, &typeface, faults),
            typeface,
            wear: Wear::of(&theme),
            bound: bound(&config),
            themes: loaded.themes,
            config,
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
            design: self.config.window.design,
            padding: self.config.window.padding,
            has_marks: self.config.terminal.command_marks,
            has_the_panel,
        }
    }

    fn motions(&self) -> Motions {
        Motions {
            cursor: self.config.cursor.motion,
            scrolls: self.config.terminal.smooth_scrolling,
            is_still: self.is_still,
        }
    }

    fn colours(&self) -> Colours {
        Colours {
            foreground: self.theme.foreground,
            background: self.theme.background,
            cursor: self.theme.cursor,
            indexed: std::array::from_fn(|index| self.theme.indexed(index as u8)),
        }
    }
}

impl App {
    fn new(
        arguments: Arguments,
        places: Places,
        loaded: Loaded,
        window: Window,
        fonts: Arc<Fonts>,
        herald: Herald,
        news: Receiver<News>,
    ) -> Result<Self> {
        let mut faults = loaded.faults.clone();

        let dress = Dress::of(loaded, &fonts, &mut faults)?;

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

        let floating = Layout::size_for(dress.first_size(), cell, &arranged, &measure);
        let tabs = Tabs::with_one(NAME.to_owned());

        window.set_least_size(LEAST_WIDTH, LEAST_HEIGHT);

        let mut arguments = arguments;

        let program = (!arguments.execute.is_empty()).then(|| Program {
            path: PathBuf::from(arguments.execute.remove(0)),
            args: arguments.execute,
        });

        Ok(Self {
            desktop: Desktop::reached(&herald),
            layout: Layout::of(
                &extent,
                &tabs,
                &measure,
                cell,
                &arranged,
                extent.chrome_look(),
            ),
            families: owned(fonts.monospace_families()),
            interface_families: owned(fonts.families()),
            host: rustix::system::uname()
                .nodename()
                .to_string_lossy()
                .into_owned(),
            size_told: None,
            size_known: None,
            on_the_taskbar: None,
            looks_after_at: None,
            ticks_at: None,
            panel: None,
            message: (!faults.is_empty()).then(|| Message::new(&faults.join("\n"), Instant::now())),
            program,
            first_folder: arguments.working_directory,
            window,
            stage: Arc::default(),
            herald,
            news,
            places,
            fonts,
            dress,
            extent,
            floating,
            serial: None,
            written: 0,
            measure,
            cell,
            tabs,
            open: HashMap::new(),
            title: NAME.to_owned(),
            pointer: Pointer::default(),
            held: Modifiers::NONE,
            swallowed: Vec::new(),
            composing: String::new(),
            question: None,
            search: None,
            is_focused: false,
            is_stale: true,
            is_urgent: true,
            resized_at: None,
            settles_at: None,
            measuring: None,
            failure: None,
            is_over: false,
        })
    }

    fn go_on(&mut self) -> Result<()> {
        while !self.is_over {
            let events = self.window.wait(self.next_deadline())?;

            for event in events {
                self.take(event);
            }

            while let Ok(news) = self.news.try_recv() {
                self.hear(news);
            }

            self.pass_the_time(Instant::now());

            if self.serial.is_some() && self.open.is_empty() {
                self.lay_out();
                self.start_the_first()?;
            }

            if self.is_stale && self.serial.is_some() && !self.is_over {
                self.redraw();
            }
        }

        self.failure.take().map_or(Ok(()), Err)
    }

    fn next_deadline(&self) -> Option<Instant> {
        [
            self.settles_at,
            self.message.as_ref().map(|message| message.until),
            self.size_told.as_ref().map(|told| told.until),
            self.looks_after_at,
            self.ticks_at,
            self.pointer.scrolls_at,
            self.measuring.as_ref().map(Measuring::next_at),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn pass_the_time(&mut self, now: Instant) {
        if self.settles_at.is_some_and(|settles| settles <= now) {
            self.settles_at = None;
            self.fit_the_shell();
        }

        for message in [&mut self.message, &mut self.size_told] {
            if message.as_ref().is_some_and(|message| message.until <= now) {
                *message = None;
                self.is_stale = true;
            }
        }

        self.look_after_the_programs(now);
        self.tick(now);
        self.scroll_while_selecting(now);
        self.type_to_measure(now);
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Configured(configured) => self.take_size(configured),
            Event::Scaled(scale) => self.take_scale(scale),
            Event::CloseAsked => self.ask_to_close_the_window(),
            Event::Seen => self.stage.seen(),
            Event::Presented { nanoseconds } => self.take_presented(nanoseconds),
            Event::Focused(is_focused) => self.take_focus(is_focused),
            Event::Key(event) => self.take_key(&event),
            Event::Held(held) => self.take_held(held),
            Event::Pointer(pointed) => self.take_pointer(pointed),
            Event::Composing { text } => self.take_composing(text),
            Event::Committed { text } => self.take_text(&text),
            Event::Arrived(arrived) => self.take_arrived(arrived),
        }
    }

    fn take_size(&mut self, configured: Configured) {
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
    }

    fn take_scale(&mut self, scale: u32) {
        if scale != self.extent.scale {
            self.extent.scale = scale;
            self.write_anew();
        }
    }

    fn take_focus(&mut self, is_focused: bool) {
        self.is_focused = is_focused;
        self.is_stale = true;

        if is_focused {
            let focused = self.tabs.focused().id;

            self.tabs.focus(focused);
        }

        if let Some(shell) = self.shell() {
            shell.tell_focus(is_focused);
        }
    }

    fn take_arrived(&mut self, arrived: Arrived) {
        match arrived.from {
            Source::Pasted(_) | Source::Dropped => self.paste(&arrived.text),
        }
    }

    fn hear(&mut self, news: News) {
        match news {
            News::Said { tab, event } => self.hear_a_program(tab, event),
            News::Ended(tab) => self.drop_tab(tab),
            News::Saved(loaded) => self.take_settings(*loaded),
            News::Pressed(pressed) => self.go_to_a_notice(pressed),

            News::IsDark(is_dark) => {
                self.dress.is_dark = is_dark;
                self.wear_the_theme();
            }

            News::IsStill(is_still) => {
                self.dress.is_still = is_still;
                self.is_stale = true;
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
        }
    }

    fn hear_a_program(&mut self, tab: TabId, event: Said) {
        match event {
            Said::Titled(title) => {
                let title = self.title_or_name(tab, title);

                if let Some(tab) = self.tabs.tab_mut(tab) {
                    tab.title = title;
                    self.is_stale = true;
                }

                self.tell_the_tab(tab);
            }

            Said::Rang => self.call_for_a_look(tab),
            Said::Progressed(progress) => self.take_progress(tab, progress),
            Said::StatusChanged(status) => self.take_status(tab, status.as_ref()),

            Said::CommandEnded { line, took, code } => {
                self.take_a_commands_end(tab, line, took, code);
            }

            Said::Notified(notification) => {
                use vibeterm_vt::Occasion;

                let is_looked_at = self.is_looked_at(tab);

                if is_looked_at && notification.occasion != Occasion::Always {
                    return;
                }

                let title = if notification.title.is_empty() {
                    self.title_of(tab)
                } else {
                    notification.title
                };

                self.desktop.show(Notice {
                    tab,
                    id: notification.id,
                    title,
                    body: notification.body,
                    urgency: notification.urgency,
                    is_reported: notification.is_reported_when_pressed,
                });
                self.noticed(tab);
                self.call_for_a_look(tab);
            }

            Said::NotificationClosed { id } => self.desktop.close(tab, id),

            Said::Copied { to, text } => {
                let to = match to {
                    vibeterm_vt::Clipboard::Clipboard => Clipboard::Clipboard,
                    vibeterm_vt::Clipboard::Primary => Clipboard::Primary,
                };

                self.window.copy(to, &text);
            }

            Said::Pointed(named) => {
                if let Some(open) = self.open.get_mut(&tab) {
                    open.pointer = named.as_deref().and_then(PointerShape::named);
                    self.point();
                }
            }
        }
    }

    fn is_looked_at(&self, tab: TabId) -> bool {
        self.is_focused && self.tabs.focused().id == tab
    }

    fn call_for_a_look(&mut self, tab: TabId) {
        self.mark(tab, Mark::Called);
    }

    fn mark(&mut self, tab: TabId, mark: Mark) {
        if self.is_looked_at(tab) {
            return;
        }

        if let Some(tab) = self.tabs.tab_mut(tab) {
            tab.mark = tab.mark.or(Some(mark));
            self.is_stale = true;
        }

        self.tell_the_tab(tab);

        if !self.is_focused {
            self.window.ask_for_attention();
        }
    }

    fn go_to_a_notice(&mut self, pressed: Pressed) {
        self.focus(pressed.tab);

        if let Some(token) = pressed.token {
            self.window.come_forward(token);
        }

        if pressed.is_reported
            && let Some(Open { shell, .. }) = self.open.get(&pressed.tab)
        {
            let id = pressed.id.unwrap_or_else(|| "0".to_owned());

            shell.write(format!("\x1b]99;i={id};\x1b\\").as_bytes());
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
    }

    fn fit_the_shell(&mut self) {
        let Layout { grid, cell, .. } = self.layout;

        if let Some(shell) = self.shell() {
            shell.resize(grid, cell);
        }
    }

    fn fit_when_settled(&mut self) {
        let Some(shell) = self.shell() else {
            return;
        };

        let is_fit = {
            let terminal = shell.terminal();

            terminal.size() == self.layout.grid && terminal.cell() == self.layout.cell
        };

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
            self.fit_the_shell();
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
        let radius = extent.radius(self.design());

        let is_opaque = !extent.is_see_through
            || radius == 0.0 && self.dress.config.window.opacity.of_one() >= 1.0;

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
            },
            window: extent.window(),
            radius,
            shadow: extent.shadow(),
            opacity: self.dress.config.window.opacity.of_one(),
            wear: self.dress.wear,
            measure: self.measure.clone(),
            selection: self.dress.theme.selection,
            writing: Writing {
                serial: self.written,
                hand: self.dress.hand(extent.factor()),
            },
            screen: self.on_screen(),
            is_focused: self.is_focused
                && self.question.is_none()
                && !self.has_the_panel_the_keys(),
            working: if self.dress.config.terminal.progress_bar {
                self.tabs.focused().working
            } else {
                Working::Not
            },
            motions: self.dress.motions(),
            shapes: self.shapes(),
        };

        self.stage.show(frame, self.is_urgent);
        self.is_stale = false;
        self.is_urgent = false;
    }

    fn design(&self) -> Design {
        self.dress.config.window.design
    }

    fn chrome_look(&self) -> ChromeLook {
        let cover = if let Some(question) = &self.question {
            Some(Cover::Question(match question.means {
                Asking::CloseTab(tab) => Some(tab),
                Asking::CloseWindow => None,
            }))
        } else if self.panel.is_some() {
            Some(Cover::Settings)
        } else if self.search.is_some() {
            Some(Cover::Search)
        } else {
            self.message
                .as_ref()
                .or(self.size_told.as_ref())
                .map(|_| Cover::Message)
        };

        ChromeLook {
            is_reached: self.pointer.is_at_the_chrome,
            is_named: self.held.has(Modifiers::ALT) && self.design() == Design::Island,
            cover,
            ..self.extent.chrome_look()
        }
    }

    fn scrollbar(&self) -> Scrollbar {
        let padding = self.measure.of(f32::from(self.dress.config.window.padding));

        let mut scrollbar = Scrollbar::of(self.design(), self.layout.body, padding, &self.measure);

        scrollbar.is_pointed = self.pointer.is_at_the_scrollbar;
        scrollbar
    }

    fn on_screen(&self) -> Option<OnScreen> {
        let window = self.extent.window();
        let design = self.design();

        if self.panel.is_some() && Panel::covers_the_terminal(design) {
            return None;
        }

        self.shell().map(|shell| OnScreen {
            on: self.layout.cells.moved(window.x, window.y),
            track: Track::of(design, self.layout.body, &self.measure),
            scrollbar: self.scrollbar(),
            marks: self.dress.config.terminal.command_marks.then_some(Marks {
                design,
                margin: self.layout.margin,
            }),
            composing: self.composing.clone(),
            pointed: self.pointer.link.clone(),
            shell,
        })
    }

    fn shapes(&self) -> Vec<vibeterm_ui::Shape> {
        let mut sketch = Sketch::new(&self.dress.wear, &self.measure);
        let chrome = self.layout.chrome.as_ref();
        let room = self.room_beside_the_panel();

        if let Some(chrome) = chrome {
            let chord = self
                .dress
                .config
                .keys
                .of(Action::WaitingTab)
                .first()
                .map(ToString::to_string)
                .unwrap_or_default();

            chrome.draw(
                &self.tabs,
                self.layout.window,
                self.pointer.over_the_chrome,
                self.chrome_look(),
                &chord,
                &mut sketch,
            );
        }

        if let Some(panel) = &self.panel {
            panel.draw(&self.around(), &mut sketch);
        }

        if let Some(search) = &self.search {
            search.draw(&room, &mut sketch);
        }

        if let Some(message) = self.message.as_ref().or(self.size_told.as_ref()) {
            let is_alone = self.panel.is_none() && self.search.is_none() && self.question.is_none();
            let mut room = room.opposite(chrome, self.tabs.the_one_that_waits());

            if !is_alone {
                room.design = Design::Beside;
            }

            message.draw(&room, &mut sketch);
        }

        if let Some(question) = &self.question {
            question.draw(&self.room_to_ask_in(), &mut sketch);
        }

        sketch.shapes
    }

    fn room_beside_the_panel(&self) -> Room {
        let mut room = self.layout.room;

        room.body = self.layout.body;
        room
    }

    fn room_to_ask_in(&self) -> Room {
        let about = match self.question.as_ref().map(|question| question.means) {
            Some(Asking::CloseTab(tab)) => Some(tab),
            _ => None,
        };

        self.layout
            .room
            .hung_from(self.layout.chrome.as_ref(), about)
    }

    fn tell_the_size(&mut self) {
        let grid = self.layout.grid;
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
        let title = &self.tabs.focused().title;

        if *title != self.title {
            self.title.clone_from(title);
            self.window.set_title(title);
        }
    }

    fn shell(&self) -> Option<Arc<Shell>> {
        self.open
            .get(&self.tabs.focused().id)
            .map(|open| Arc::clone(&open.shell))
    }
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
        pixels: font.size.points() * PIXELS_A_POINT * zoom * scale,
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

fn bound(config: &Config) -> Vec<(Chord, Action)> {
    Action::ALL
        .iter()
        .flat_map(|action| {
            config
                .keys
                .of(*action)
                .into_iter()
                .map(|chord| (chord, *action))
        })
        .collect()
}

fn typeface_of(config: &Config, fonts: &Fonts, faults: &mut Vec<String>) -> Result<Typeface> {
    if let Some(family) = &config.font.family {
        match fonts.family(family) {
            Ok(typeface) => return Ok(typeface),
            Err(error) => faults.push(in_a_line(&error)),
        }
    }

    Ok(fonts.monospace()?)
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
