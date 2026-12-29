mod carrying;
mod closing;
mod keyboard;
mod measuring;
mod palette;
mod panes;
mod pointer;
mod settings;
mod tabs;
mod watched;

use std::{
    collections::HashMap,
    mem,
    net::Shutdown,
    os::unix::net::UnixStream,
    path::PathBuf,
    process,
    sync::{Arc, mpsc::Receiver},
    time::{Duration, Instant},
};

use carrying::Carrying;
pub use carrying::Moved;
use closing::Shut;
use measuring::Measuring;
use palette::Choice;
use pointer::Pointer;
use vibeterm_config::{Action, Chord, Config, Design};
use vibeterm_core::{CellSize, GridSize, Key, Modifiers};
use vibeterm_font::{Fonts, Hinting, Lettering, Prose, Typeface};
use vibeterm_pty::Program;
use vibeterm_render::{Hand, Marks, interface_measure, metrics_at};
use vibeterm_theme::Theme;
use vibeterm_ui::{
    ChromeLook, Cover, Landing, Mark, Measure, Message, Palette, PaneId, Panel, Question, Room,
    Scrollbar, Search, Sketch, TabId, Tabs, Track, Wear, Working, draw_what_is_pulled,
};
use vibeterm_vk::Wanted;
use vibeterm_vt::{Colours, Event as Said};
use vibeterm_wayland::{
    Arrived, Can, Clipboard, Configured, Event, PointerShape, SCALE_ONE, Shown, Source, States,
    Window,
};
use watched::Watched;

use crate::{
    APP_ID,
    desktop::Notice,
    doctor::PIXELS_A_POINT,
    drawing::{Artist, draw, instance_in_the_making},
    error::Result,
    house::{Address, Dragging, Environment, House, Opening, WindowId},
    layout::{Arranged, Extent, Layout, Place},
    loaded::{Loaded, in_a_line},
    motion::Motions,
    news::{Herald, News, Pressed},
    shell::Shell,
    stage::{Frame, OnScreen, Stage, Writing},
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
    waited_for_by: Option<UnixStream>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Closing {
    Tab(TabId),
    Pane(PaneId),
    Window,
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
    house: Arc<House>,
    id: WindowId,
    window: Window,
    stage: Arc<Stage>,
    herald: Herald,
    news: Receiver<News>,
    host: String,
    families: Vec<String>,
    interface_families: Vec<String>,
    dress: Dress,
    program: Option<Program>,
    first_folder: Option<PathBuf>,
    environment: Option<Environment>,
    waited_for_by: Option<UnixStream>,
    has_started: bool,

    extent: Extent,
    floating: (u32, u32),
    serial: Option<u32>,
    written: u64,
    measure: Measure,
    cell: CellSize,
    layout: Layout,

    tabs: Tabs,
    open: HashMap<PaneId, Open>,
    shut: Vec<Shut>,
    title: String,
    told_the_focus: Option<PaneId>,

    carrying: Option<Carrying>,
    guest: Option<Dragging>,
    guest_at: Option<(f32, f32)>,
    landing: Option<Landing>,
    landed: Option<Landing>,

    pointer: Pointer,
    held: Modifiers,
    swallowed: Vec<Key>,
    composing: String,
    question: Option<Question<Closing>>,
    search: Option<Search>,
    palette: Option<Palette<Choice>>,
    panel: Option<Box<Panel>>,
    message: Option<Message>,
    size_told: Option<Message>,
    size_known: Option<Measured>,
    on_the_taskbar: Option<u8>,

    is_hidden: bool,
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

pub fn run(house: &Arc<House>, id: WindowId, mut opening: Opening) -> Result<()> {
    let instance = opening
        .instance
        .take()
        .unwrap_or_else(instance_in_the_making);
    let is_measuring = opening.is_measuring;
    let is_carried = opening.hung.is_some();
    let loaded = Loaded::from(&house.places);
    let window = Window::open(
        &house.wire,
        vibeterm_wayland::Opening {
            app_id: APP_ID,
            title: NAME,
            token: opening.token.take(),
            hung: opening.hung.take(),
        },
    )?;
    let (herald, news) = Herald::to(window.waker());

    let mut app = App::new(Arc::clone(house), id, opening, loaded, window, herald, news)?;

    if is_measuring {
        if !app.window.can_tell_the_time() {
            return Err(crate::error::Error::CannotTellTheTime);
        }

        app.program = Some(Measuring::what_echoes());
        app.measuring = Some(Measuring::new());
    }

    app.pointer.is_at_the_chrome = is_carried;
    house.move_in(id, app.address());

    let moved: Vec<Arc<Shell>> = app
        .open
        .values()
        .map(|open| Arc::clone(&open.shell))
        .collect();

    Shell::move_together(&moved, &app.address(), || {});
    moved
        .iter()
        .for_each(|shell| shell.wear(app.dress.colours()));

    let artist = Artist {
        canvas: app.window.canvas(),
        fonts: Arc::clone(&house.fonts),
        wanted: Wanted {
            named: app.dress.config.window.gpu.clone(),
            compositors: app.window.main_device(),
        },
        stage: Arc::clone(&app.stage),
        herald: app.herald.clone(),
        wants_the_time: is_measuring,
    };

    let is_drawn = draw(artist, instance);
    let ended = app.go_on();

    app.send_the_guest_away();
    house.move_out(id);
    app.leave_what_came_late();
    app.stage.end();
    app.hang_everything_up();

    if is_drawn.recv_timeout(LONGEST_FAREWELL).is_err() {
        if house.is_the_last(id) {
            process::exit(0);
        }

        mem::forget(app);
    }

    ended
}

impl Open {
    fn hang_up(&self) {
        self.shell.hang_up();

        if let Some(stream) = &self.waited_for_by {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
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
        house: Arc<House>,
        id: WindowId,
        opening: Opening,
        loaded: Loaded,
        window: Window,
        herald: Herald,
        news: Receiver<News>,
    ) -> Result<Self> {
        let mut faults = loaded.faults.clone();

        let Opening {
            program,
            folder,
            environment,
            moved,
            size,
            waited_for_by,
            ..
        } = opening;
        let mut dress = Dress::of(loaded, &house.fonts, &mut faults)?;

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

        let floating =
            size.unwrap_or_else(|| Layout::size_for(dress.first_size(), cell, &arranged, &measure));
        let has_started = moved.is_some();
        let mut open = HashMap::new();

        let tabs = match moved {
            Some(moved) => {
                open.extend(moved.open);
                Tabs::with(moved.tab)
            }

            None => Tabs::with_one(NAME.to_owned()),
        };

        window.set_least_size(LEAST_WIDTH, LEAST_HEIGHT);

        Ok(Self {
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
            ticks_at: None,
            panel: None,
            message: (!faults.is_empty()).then(|| Message::new(&faults.join("\n"), Instant::now())),
            program,
            first_folder: folder,
            environment,
            waited_for_by,
            has_started,
            carrying: None,
            guest: None,
            guest_at: None,
            landing: None,
            landed: None,
            shut: Vec::new(),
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
            serial: None,
            written: 0,
            measure,
            cell,
            tabs,
            open,
            title: NAME.to_owned(),
            pointer: Pointer::default(),
            held: Modifiers::NONE,
            swallowed: Vec::new(),
            composing: String::new(),
            question: None,
            search: None,
            palette: None,
            is_hidden: false,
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

            if self.serial.is_some() && !self.has_started {
                self.has_started = true;
                self.lay_out();
                self.start_the_first()?;
            }

            if self.is_stale && self.serial.is_some() && !self.is_over {
                self.redraw();
            }
        }

        self.failure.take().map_or(Ok(()), Err)
    }

    fn leave_what_came_late(&self) {
        for news in self.news.try_iter() {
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
            self.ticks_at,
            self.pointer.scrolls_at,
            self.first_to_go(),
            self.measuring.as_ref().map(Measuring::next_at),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn pass_the_time(&mut self, now: Instant) {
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
        self.tick(now);
        self.scroll_while_selecting(now);
        self.type_to_measure(now);
    }

    fn take(&mut self, event: Event) {
        match event {
            Event::Configured(configured) => self.take_size(configured),
            Event::Scaled(scale) => self.take_scale(scale),
            Event::CloseAsked => self.ask_to_close_the_window(),

            Event::Seen => {
                self.stage.seen();
                self.house.learn_the_fonts(&self.dress.typeface);
            }

            Event::Presented { nanoseconds } => self.take_presented(nanoseconds),
            Event::Focused(is_focused) => self.take_focus(is_focused),
            Event::Key(event) => self.take_key(&event),
            Event::Held(held) => self.take_held(held),
            Event::Pointer(pointed) => self.take_pointer(pointed),
            Event::Composing { text } => self.take_composing(text),
            Event::Committed { text } => self.take_text(&text),
            Event::Arrived(arrived) => self.take_arrived(arrived),
            Event::Carried(carried) => self.take_carried(carried),
            Event::Dragged(dragged) => self.take_dragged(dragged),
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

        self.tell_the_focus();
    }

    fn take_arrived(&mut self, arrived: Arrived) {
        match arrived.from {
            Source::Pasted(_) | Source::Dropped => self.paste(&arrived.text),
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

            News::HasGone(tab) => {
                if self.is_a_guest(tab) {
                    self.landed = None;
                    self.send_the_guest_away();
                }
            }

            News::Said { pane, event } => self.hear_a_program(pane, event),
            News::Ended(pane) => self.end_the_pane(pane),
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

                self.tell_the_tab(pane);
            }

            Said::Rang => self.call_for_a_look(pane),
            Said::Progressed(progress) => self.take_progress(pane, progress),
            Said::StatusChanged(status) => self.take_status(pane, status.as_ref()),

            Said::CommandEnded { line, took, code } => {
                self.take_a_commands_end(pane, line, took, code);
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
                    open.pointer = named.as_deref().and_then(PointerShape::named);
                    self.point();
                }
            }
        }
    }

    fn is_looked_at(&self, pane: PaneId) -> bool {
        self.is_focused && self.tabs.focused().is_shown(pane)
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

        self.tell_the_tab(pane);

        if !self.is_focused {
            self.window.ask_for_attention();
        }
    }

    fn go_to_a_notice(&mut self, pressed: Pressed) {
        self.give_the_terminal_the_keys();
        self.focus_pane(pressed.pane);

        if let Some(token) = pressed.token {
            self.window.come_forward(token);
        }

        if pressed.is_reported
            && let Some(Open { shell, .. }) = self.open.get(&pressed.pane)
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
            design: self.design(),
            is_hidden: self.is_hidden,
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
            screens: self.on_screen(),
            is_focused: self.is_focused
                && self.question.is_none()
                && self.palette.is_none()
                && !self.has_the_panel_the_keys(),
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
                Closing::Tab(tab) => Some(tab),
                Closing::Pane(_) | Closing::Window => None,
            }))
        } else if self.palette.is_some() {
            Some(Cover::Palette)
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

    fn scrollbar(&self, place: &Place) -> Scrollbar {
        let padding = self.measure.of(f32::from(self.dress.config.window.padding));

        let mut scrollbar = Scrollbar::of(
            place.pane,
            self.design(),
            place.body,
            padding,
            &self.measure,
        );

        scrollbar.is_pointed = self.pointer.is_at_the_scrollbar && self.aimed() == place.pane;
        scrollbar
    }

    fn is_covered(&self) -> bool {
        self.panel.is_some() && Panel::covers_the_terminal(self.design())
    }

    fn on_screen(&self) -> Vec<OnScreen> {
        if self.is_covered() {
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
        let design = self.design();
        let terminal = &self.dress.config.terminal;
        let has_the_keys = place.pane == self.focused_pane();

        Some(OnScreen {
            shell: Arc::clone(&self.open.get(&place.pane)?.shell),
            on: place.cells.moved(window.x, window.y),
            within: place.body.moved(window.x, window.y),
            has_the_keys,
            working: self
                .tabs
                .pane(place.pane)
                .filter(|_| terminal.progress_bar)
                .map_or(Working::Not, |pane| pane.working),
            track: Track::of(design, place.body, &self.measure),
            scrollbar: self.scrollbar(place),
            marks: terminal.command_marks.then_some(Marks {
                design,
                margin: self.layout.margin,
            }),
            composing: if has_the_keys {
                self.composing.clone()
            } else {
                String::new()
            },
            pointed: self
                .pointer
                .link
                .clone()
                .filter(|_| self.aimed() == place.pane),
        })
    }

    fn shapes(&self) -> Vec<vibeterm_ui::Shape> {
        let mut sketch = Sketch::new(&self.dress.wear, &self.measure);
        let chrome = self.layout.chrome.as_ref();
        let room = self.room_beside_the_panel();

        if !self.is_covered() {
            self.panes_drawn().draw(&mut sketch);

            if let Some(landing) = self.landing {
                landing.draw(self.design(), &self.layout.parted.panes, &mut sketch);
            }
        }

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
            let is_alone = self.panel.is_none()
                && self.search.is_none()
                && self.palette.is_none()
                && self.question.is_none();
            let mut room = room.opposite(chrome, self.tabs.the_one_that_waits());

            if !is_alone {
                room.design = Design::Beside;
            }

            message.draw(&room, &mut sketch);
        }

        if let Some(palette) = &self.palette {
            palette.draw(&self.room_of_the_palette(), &mut sketch);
        }

        if let Some(question) = &self.question {
            question.draw(&self.room_to_ask_in(), &mut sketch);
        }

        if let Some(pull) = self.pointer.pulled_pane() {
            draw_what_is_pulled(
                &self.title_of(pull.pane),
                (self.pointer.x, self.pointer.y),
                self.design(),
                self.layout.window,
                &mut sketch,
            );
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
            Some(Closing::Tab(tab)) => Some(tab),
            _ => None,
        };

        self.layout
            .room
            .hung_from(self.layout.chrome.as_ref(), about)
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
