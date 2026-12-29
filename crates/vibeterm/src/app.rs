mod keyboard;
mod measuring;
mod pointer;
mod settings;
mod tabs;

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
use vibeterm_config::{Action, Chord, Config};
use vibeterm_core::{CellSize, GridSize, Key, Modifiers};
use vibeterm_font::{Fonts, Typeface};
use vibeterm_pty::Program;
use vibeterm_render::{interface_measure, metrics_at};
use vibeterm_theme::Theme;
use vibeterm_ui::{Measure, Message, Panel, Question, Search, Sketch, TabId, Tabs, Wear};
use vibeterm_vk::{Instance, Wanted};
use vibeterm_vt::{Colours, Event as Said, Progress};
use vibeterm_wayland::{
    Arrived, Can, Clipboard, Configured, Event, PointerShape, SCALE_ONE, Shown, Source, States,
    Window,
};

use crate::{
    APP_ID,
    cli::Arguments,
    desktop::{Desktop, Notice},
    doctor::PIXELS_A_POINT,
    drawing::{Artist, draw},
    error::Result,
    layout::{Extent, Layout},
    loaded::{Loaded, in_a_line},
    news::{Herald, News, Pressed},
    places::Places,
    shell::Shell,
    stage::{Frame, OnScreen, Stage, Writing},
    watching,
};

const NAME: &str = "vibeterm";
const SETTLES_IN: Duration = Duration::from_millis(60);
const LONGEST_FAREWELL: Duration = Duration::from_secs(1);
const FIRST_SIZE: GridSize = GridSize {
    columns: std::num::NonZeroU16::new(110).unwrap(),
    rows: std::num::NonZeroU16::new(32).unwrap(),
};
const LEAST_WIDTH: u32 = 320;
const LEAST_HEIGHT: u32 = 160;

enum Content {
    Shell {
        shell: Arc<Shell>,
        pointer: Option<PointerShape>,
    },
    Settings(Box<Panel>),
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
    bound: Vec<(Chord, Action)>,
    is_dark: bool,
    zoom: f32,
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
    contents: HashMap<TabId, Content>,
    title: String,

    pointer: Pointer,
    held: Modifiers,
    swallowed: Vec<Key>,
    composing: String,
    question: Option<Question<Asking>>,
    search: Option<Search>,
    message: Option<Message>,

    is_focused: bool,
    is_stale: bool,
    is_urgent: bool,
    resized_at: Option<Instant>,
    settles_at: Option<Instant>,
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
    app.contents.values().for_each(|content| {
        if let Content::Shell { shell, .. } = content {
            shell.hang_up();
        }
    });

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

        Ok(Self {
            typeface: typeface_of(&config, fonts, faults)?,
            wear: Wear::of(&theme),
            bound: bound(&config),
            themes: loaded.themes,
            config,
            theme,
            is_dark,
            zoom: 1.0,
        })
    }

    fn pixels(&self, scale: f32) -> f32 {
        self.config.font.size.points() * PIXELS_A_POINT * self.zoom * scale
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
        let measure = interface_measure(&dress.typeface, extent.factor());
        let cell = metrics_at(&dress.typeface, dress.pixels(extent.factor())).cell;
        let padding = dress.config.window.padding;
        let floating = Layout::size_for(FIRST_SIZE, cell, padding, &measure);
        let tabs = Tabs::with_one(NAME.to_owned());

        window.set_least_size(LEAST_WIDTH, LEAST_HEIGHT);

        let mut arguments = arguments;
        let program = (!arguments.execute.is_empty()).then(|| Program {
            path: PathBuf::from(arguments.execute.remove(0)),
            args: arguments.execute,
        });

        Ok(Self {
            desktop: Desktop::reached(&herald),
            layout: Layout::of(&extent, &tabs, &measure, cell, padding),
            families: fonts
                .monospace_families()
                .into_iter()
                .map(str::to_owned)
                .collect(),
            host: rustix::system::uname()
                .nodename()
                .to_string_lossy()
                .into_owned(),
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
            contents: HashMap::new(),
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

            if self.serial.is_some() && self.contents.is_empty() {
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

        if self
            .message
            .as_ref()
            .is_some_and(|message| message.until <= now)
        {
            self.message = None;
            self.is_stale = true;
        }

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
            }

            Said::Rang => self.call_for_a_look(tab),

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
                self.call_for_a_look(tab);
            }

            Said::NotificationClosed { id } => self.desktop.close(tab, id),

            Said::Progressed(progress) => {
                if let Some(tab) = self.tabs.tab_mut(tab) {
                    tab.working = working(progress);
                    self.is_stale = true;
                }
            }

            Said::Copied { to, text } => {
                let to = match to {
                    vibeterm_vt::Clipboard::Clipboard => Clipboard::Clipboard,
                    vibeterm_vt::Clipboard::Primary => Clipboard::Primary,
                };

                self.window.copy(to, &text);
            }

            Said::Pointed(named) => {
                if let Some(Content::Shell { pointer, .. }) = self.contents.get_mut(&tab) {
                    *pointer = named.as_deref().and_then(PointerShape::named);
                    self.point();
                }
            }
        }
    }

    fn is_looked_at(&self, tab: TabId) -> bool {
        self.is_focused && self.tabs.focused().id == tab
    }

    fn call_for_a_look(&mut self, tab: TabId) {
        if self.is_looked_at(tab) {
            return;
        }

        if let Some(tab) = self.tabs.tab_mut(tab) {
            tab.is_marked = true;
            self.is_stale = true;
        }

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
            && let Some(Content::Shell { shell, .. }) = self.contents.get(&pressed.tab)
        {
            let id = pressed.id.unwrap_or_else(|| "0".to_owned());

            shell.write(format!("\x1b]99;i={id};\x1b\\").as_bytes());
        }
    }

    fn say(&mut self, text: &str) {
        self.message = Some(Message::new(text, Instant::now()));
        self.is_stale = true;
    }

    fn say_what_failed(&mut self, error: &dyn std::error::Error) {
        self.say(&in_a_line(error));
    }

    fn write_anew(&mut self) {
        let scale = self.extent.factor();

        self.measure = interface_measure(&self.dress.typeface, scale);
        self.cell = metrics_at(&self.dress.typeface, self.dress.pixels(scale)).cell;
        self.written += 1;
        self.is_stale = true;
        self.is_urgent = true;
    }

    fn lay_out(&mut self) {
        let padding = self.dress.config.window.padding;

        self.layout = Layout::of(&self.extent, &self.tabs, &self.measure, self.cell, padding);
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
        self.fit_when_settled();
        self.tell_the_title();
        self.point();

        let extent = self.extent;
        let is_opaque = !extent.is_see_through
            || extent.radius() == 0.0 && self.dress.config.window.opacity.of_one() >= 1.0;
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
            radius: extent.radius(),
            shadow: extent.shadow(),
            opacity: self.dress.config.window.opacity.of_one(),
            wear: self.dress.wear,
            measure: self.measure,
            selection: self.dress.theme.selection,
            writing: Writing {
                serial: self.written,
                typeface: self.dress.typeface.clone(),
                pixels: self.dress.pixels(extent.factor()),
                scale: extent.factor(),
            },
            screen: self.on_screen(),
            is_focused: self.is_focused && self.question.is_none(),
            shapes: self.shapes(),
        };

        self.stage.show(frame, self.is_urgent);
        self.is_stale = false;
        self.is_urgent = false;
    }

    fn on_screen(&self) -> Option<OnScreen> {
        let window = self.extent.window();

        self.shell().map(|shell| OnScreen {
            on: self.layout.cells.moved(window.x, window.y),
            within: self.layout.body,
            composing: self.composing.clone(),
            pointed: self.pointer.link.clone(),
            shell,
        })
    }

    fn shapes(&self) -> Vec<vibeterm_ui::Shape> {
        let mut sketch = Sketch::new(&self.dress.wear, &self.measure);
        let body = self.layout.body;

        if let Some(Content::Settings(panel)) = self.contents.get(&self.tabs.focused().id) {
            panel.draw(body, &self.told(), &mut sketch);
        }

        if let Some(bar) = &self.layout.bar {
            bar.draw(
                &self.tabs,
                self.pointer.over_the_bar,
                self.extent.bar_look(),
                &mut sketch,
            );
        }

        if let Some(search) = &self.search {
            search.draw(body, &mut sketch);
        }

        if let Some(message) = &self.message {
            message.draw(body, &mut sketch);
        }

        if let Some(question) = &self.question {
            question.draw(body, &mut sketch);
        }

        sketch.shapes
    }

    fn tell_the_title(&mut self) {
        let title = &self.tabs.focused().title;

        if *title != self.title {
            self.title.clone_from(title);
            self.window.set_title(title);
        }
    }

    fn shell(&self) -> Option<Arc<Shell>> {
        match self.contents.get(&self.tabs.focused().id)? {
            Content::Shell { shell, .. } => Some(Arc::clone(shell)),
            Content::Settings(_) => None,
        }
    }
}

fn working(progress: Progress) -> vibeterm_ui::Working {
    use vibeterm_ui::Working;

    match progress {
        Progress::None => Working::Not,
        Progress::Percent(percent) => Working::Somewhat(percent),
        Progress::Failed(_) => Working::Failed,
        Progress::Going => Working::Going,
        Progress::Paused(percent) => Working::Paused(percent),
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
