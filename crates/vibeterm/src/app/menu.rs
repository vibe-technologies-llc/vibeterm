use std::{
    ffi::OsStr,
    path::PathBuf,
    time::{Duration, Instant},
};

use vibeterm_config::{Action, Change, MenuItem, Said};
use vibeterm_core::{Key, KeyEvent, Stroke};
use vibeterm_ui::{Entry, Icon, Menu, Picked, Tab, TabId, icon_of_an_item};
use vibeterm_vt::{Found, WhatToCopy, laid_bare};
use vibeterm_wayland::{Clipboard, PointerButton};

use super::App;
use crate::{
    opening::{by_the_desktop, started_beside},
    remote::Connection,
    seeking::{Opens, Thing, Wanted},
    transfer::name_in,
};

const LONGEST_WAIT: Duration = Duration::from_millis(60);
const LONGEST_LOOKED_UP: usize = 400;
const LONGEST_SHOWN: usize = 22;
const MOST_HOSTS: usize = 12;
const MOST_LAYOUTS: usize = 12;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Deed {
    Do(Action),
    Open(Thing),
    CopyThing(Thing),
    OpenFolder(PathBuf),
    CopyPath(PathBuf),
    LookUp(String),
    Download(String),
    BrowseThere,
    RunAgain(u64),
    CopyCommand(u64),
    CopyBoth(u64),
    Change(Change),
    CopyOutput(u64),
    SelectOutput(u64),
    EditOutput(u64),
    Connect(String),
    OpenLayout(String),
    SaveLayout,
    Name(TabId),
    OpenAnother(TabId),
    GiveAWindow(TabId),
    Close(TabId),
    CloseTheOthers(TabId),
    CloseWhatIsAfter(TabId),
}

#[derive(Clone, Copy, Debug)]
struct Output {
    line: u64,
    is_the_last: bool,
    has_its_command: bool,
    can_run_again: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Awaited {
    at: (f32, f32),
    line: Option<u64>,
    path: Option<String>,
    is_by_keys: bool,
    asked: Instant,
    pub until: Instant,
}

type Item = Entry<Deed>;
type Offered = (MenuItem, Item);

fn offered(kind: MenuItem, text: impl Into<String>, means: Deed) -> Offered {
    (kind, item(icon_of_an_item(kind), text, means))
}

fn item(icon: Icon, text: impl Into<String>, means: Deed) -> Item {
    Item {
        means,
        icon,
        text: text.into(),
        about: String::new(),
        chords: Vec::new(),
        marked: None,
    }
}

impl App {
    fn act(&self, icon: Icon, text: &str, action: Action) -> Item {
        let chords = self.dress.config.keys.of(action);

        Item {
            chords: chords.iter().take(1).map(ToString::to_string).collect(),
            ..item(icon, text, Deed::Do(action))
        }
    }

    fn offer(&self, kind: MenuItem, action: Action) -> Offered {
        self.offer_as(kind, kind.label(), action)
    }

    fn offer_as(&self, kind: MenuItem, text: &str, action: Action) -> Offered {
        (kind, self.act(icon_of_an_item(kind), text, action))
    }

    pub(super) fn ask_for_a_menu(&mut self) {
        let Some(shell) = self.shell() else {
            return;
        };
        let is_over_the_cells = self.is_over_the_cells();
        let under = self.point_under();

        let found = is_over_the_cells
            .then(|| {
                self.found_under(&shell).or_else(|| {
                    let found = shell.terminal().everything_found();

                    found.into_iter().find(|found| {
                        matches!(found, Found::Commit(link) if link.on.iter().any(|(line, columns)| {
                            *line == under.line && columns.contains(&under.column)
                        }))
                    })
                })
            })
            .flatten();

        self.await_a_menu(
            (self.pointer.x, self.pointer.y),
            is_over_the_cells.then_some(under.line),
            found,
            false,
        );
    }

    pub(super) fn open_a_menu_at_the_cursor(&mut self) {
        let Some(shell) = self.shell() else {
            return;
        };
        let Some(place) = self.layout.place_of(self.focused_pane()).copied() else {
            return;
        };
        let cursor = shell.terminal().cursor();
        let cell = self.layout.cell;

        let at = (
            place.cells.x + f32::from(cursor.column) * cell.width.get() as f32,
            place.cells.y + (f32::from(cursor.row) + 1.0) * cell.height.get() as f32,
        );

        self.leave_the_naming();
        self.leave_the_palette();
        self.await_a_menu(at, None, None, true);
    }

    fn await_a_menu(
        &mut self,
        at: (f32, f32),
        line: Option<u64>,
        found: Option<Found>,
        is_by_keys: bool,
    ) {
        let Some(shell) = self.shell() else {
            return;
        };
        let asked = Instant::now();
        let path = match &found {
            Some(Found::Path(paths)) => paths.first().map(|seen| seen.path.clone()),
            _ => None,
        };

        self.menu_awaited = Some(Awaited {
            at,
            line,
            path: path.filter(|path| looks_like_a_path(path)),
            is_by_keys,
            asked,
            until: asked + LONGEST_WAIT,
        });
        self.seeker.ask(Wanted::Menu {
            shell,
            host: self.host.clone(),
            found,
            asked,
        });
    }

    pub(super) fn take_what_the_menu_waits_for(
        &mut self,
        asked: Instant,
        thing: Option<Thing>,
        folder: Option<PathBuf>,
    ) {
        if let Some(awaited) = self.menu_awaited.take_if(|awaited| awaited.asked == asked) {
            self.open_the_menu_of_the_screen(&awaited, thing, folder);
        }
    }

    pub(super) fn open_the_menu_when_due(&mut self, now: Instant) {
        if let Some(awaited) = self.menu_awaited.take_if(|awaited| awaited.until <= now) {
            self.open_the_menu_of_the_screen(&awaited, None, None);
        }
    }

    fn open_the_menu_of_the_screen(
        &mut self,
        awaited: &Awaited,
        thing: Option<Thing>,
        folder: Option<PathBuf>,
    ) {
        let Some(shell) = self.shell() else {
            return;
        };

        let (selected, output) = {
            let terminal = shell.terminal();
            let here = awaited
                .line
                .filter(|line| terminal.output_at(*line).is_some());

            let line = here.or_else(|| terminal.line_of_the_last_output());

            (
                terminal.selected_text(),
                line.map(|line| Output {
                    line,
                    is_the_last: here.is_none(),
                    has_its_command: terminal.command_of_the_output_at(line).is_some(),
                    can_run_again: terminal.is_at_a_prompt(),
                }),
            )
        };

        let mut there = thing.map(items_of).unwrap_or_default();
        let path = awaited.path.clone().or_else(|| {
            selected
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.contains(char::is_whitespace) && looks_like_a_path(text))
                .map(str::to_owned)
        });

        if let Some(path) = path.filter(|_| self.connection_of(shell.pane).is_ok()) {
            there.push(offered(
                MenuItem::Download,
                format!("Download {}", shortened(&name_in(&path))),
                Deed::Download(path),
            ));
        }

        let groups = [
            there,
            self.items_of_a_selection(selected.as_deref()),
            vec![
                self.offer(MenuItem::Paste, Action::Paste),
                self.offer(MenuItem::SelectAll, Action::SelectAll),
                self.offer(MenuItem::Search, Action::Search),
            ],
            output.map(|output| output.items()).unwrap_or_default(),
            folder.map(items_of_a_folder).unwrap_or_default(),
            self.items_that_open(),
            self.items_of_a_split(),
            vec![
                self.offer(MenuItem::ClearScrollback, Action::ClearScrollback),
                self.offer(MenuItem::Settings, Action::OpenSettings),
            ],
        ];
        let chosen = &self.dress.config.menu;

        let groups = groups
            .into_iter()
            .map(|group| {
                group
                    .into_iter()
                    .filter(|(kind, _)| chosen.offers(*kind))
                    .map(|(_, item)| item)
                    .collect()
            })
            .collect();

        self.show_a_menu(groups, awaited.at, awaited.is_by_keys);
    }

    fn items_of_a_selection(&self, selected: Option<&str>) -> Vec<Offered> {
        let Some(text) = selected.filter(|text| !text.trim().is_empty()) else {
            return Vec::new();
        };
        let words = in_a_row(text);
        let looks_up = (words.chars().count() <= LONGEST_LOOKED_UP)
            .then(|| address_to_look_up(&self.dress.config.terminal.web_search, &words))
            .flatten();

        std::iter::once(self.offer(MenuItem::Copy, Action::Copy))
            .chain(looks_up.map(|address| {
                let text = format!("Look up “{}” on the web", shortened(&words));

                offered(MenuItem::LookUp, text, Deed::LookUp(address))
            }))
            .collect()
    }

    fn items_that_open(&self) -> Vec<Offered> {
        let mut items = Vec::new();

        if let Ok(connection) = self.connection_of(self.focused_pane()) {
            let tab = format!("New tab on {connection}");
            let split = format!("Split onto {connection}");

            items.push(self.offer_as(MenuItem::TabThere, &tab, Action::TabThere));
            items.push(self.offer_as(MenuItem::SplitThere, &split, Action::SplitThere));
            items.push(offered(
                MenuItem::BrowseThere,
                format!("Browse the files on {connection}"),
                Deed::BrowseThere,
            ));
        }

        items.extend([
            self.offer(MenuItem::OpenTab, Action::OpenTab),
            self.offer(MenuItem::SplitRight, Action::SplitRight),
            self.offer(MenuItem::SplitDown, Action::SplitDown),
        ]);
        items
    }

    fn items_of_a_split(&self) -> Vec<Offered> {
        let tab = self.tabs.focused();

        if !tab.is_split() {
            return Vec::new();
        }

        let fills = if tab.is_filled_by_one {
            (
                MenuItem::FillTheTab,
                self.act(Icon::Restore, "Show every pane", Action::FillTheTab),
            )
        } else {
            self.offer(MenuItem::FillTheTab, Action::FillTheTab)
        };
        let types = if tab.types_in_all {
            "Type in one pane"
        } else {
            MenuItem::TypeInAll.label()
        };

        vec![
            fills,
            self.offer_as(MenuItem::TypeInAll, types, Action::TypeInAll),
            self.offer(MenuItem::PaneToTab, Action::PaneToTab),
            self.offer(MenuItem::ClosePane, Action::CloseTab),
        ]
    }

    pub(super) fn open_the_menu_of_the_pane(&mut self) {
        let bare = |offered: Vec<Offered>| {
            offered
                .into_iter()
                .filter(|(kind, _)| *kind != MenuItem::OpenTab)
                .map(|(_, item)| item)
                .collect()
        };

        self.show_a_menu(
            vec![
                bare(self.items_that_open()),
                vec![self.act(Icon::Look, "Even the panes out", Action::EvenOut)],
                bare(self.items_of_a_split()),
            ],
            (self.pointer.x, self.pointer.y),
            false,
        );
    }

    pub(super) fn open_the_menu_of_the_tab(&mut self, tab: TabId) {
        let Some(place) = self.tabs.place_of(tab) else {
            return;
        };
        let count = self.tabs.open().len();
        let is_focused = self.tabs.focused().id == tab;
        let has_connection = self
            .tabs
            .tab(tab)
            .is_some_and(|tab| self.connection_of(tab.focused()).is_ok());

        let another = if has_connection {
            "Another on the same host"
        } else {
            "Another in the same folder"
        };
        let with_chord = |entry: Item, action: Action| Item {
            chords: if is_focused {
                self.act(Icon::Plus, "", action).chords
            } else {
                Vec::new()
            },
            ..entry
        };

        let mut this = vec![
            with_chord(
                item(Icon::Pencil, "Rename", Deed::Name(tab)),
                Action::NameTab,
            ),
            item(Icon::Plus, another, Deed::OpenAnother(tab)),
        ];
        let mut close = vec![with_chord(
            item(Icon::Close, "Close", Deed::Close(tab)),
            Action::CloseTab,
        )];

        if count > 1 {
            this.push(item(
                Icon::Window,
                "Move to its own window",
                Deed::GiveAWindow(tab),
            ));
            close.push(item(
                Icon::Close,
                "Close the others",
                Deed::CloseTheOthers(tab),
            ));
        }

        if place + 1 < count {
            close.push(item(
                Icon::Close,
                "Close those to the right",
                Deed::CloseWhatIsAfter(tab),
            ));
        }

        close.extend(self.item_that_brings_back());

        let host = self.items_of_a_host(tab);

        self.show_a_menu(
            vec![this, host, close],
            (self.pointer.x, self.pointer.y),
            false,
        );
    }

    fn items_of_a_host(&self, tab: TabId) -> Vec<Item> {
        let host = self
            .tabs
            .tab(tab)
            .and_then(Tab::host)
            .filter(|host| host.can_be_ruled());

        let Some(host) = host else {
            return Vec::new();
        };
        let change = |key: &str, said: Said| Deed::Change(Change::of_a_host(&host.name, key, said));
        let next = host.colour.next().name();

        let production = if host.is_production {
            format!("{} is not production", host.name)
        } else {
            format!("Mark {} as production", host.name)
        };

        vec![
            item(
                Icon::Look,
                format!("Another colour for {}", host.name),
                change("colour", Said::Text(next.to_owned())),
            ),
            item(
                Icon::Lock,
                production,
                change("production", Said::Yes(!host.is_production)),
            ),
        ]
    }

    fn item_that_brings_back(&self) -> Option<Item> {
        self.first_to_go()
            .map(|_| self.act(Icon::Undo, "Bring back the last closed", Action::UndoClose))
    }

    pub(super) fn open_the_menu_of_what_opens(&mut self) {
        let hosts = self
            .hosts
            .iter()
            .take(MOST_HOSTS)
            .map(|host| {
                item(
                    Icon::Globe,
                    format!("ssh {host}"),
                    Deed::Connect(host.clone()),
                )
            })
            .collect();

        let mut layouts: Vec<Item> = self
            .layouts
            .iter()
            .take(MOST_LAYOUTS)
            .map(|layout| {
                item(
                    Icon::SplitRight,
                    format!("Open {}", layout.name),
                    Deed::OpenLayout(layout.name.clone()),
                )
            })
            .collect();

        layouts.push(item(
            Icon::Pencil,
            "Save this tab as a layout",
            Deed::SaveLayout,
        ));

        let mut opens = vec![
            self.act(Icon::Plus, "New tab", Action::OpenTab),
            self.act(Icon::Window, "New window", Action::OpenWindow),
        ];

        opens.extend(self.item_that_brings_back());
        self.show_a_menu(
            vec![opens, layouts, hosts],
            (self.pointer.x, self.pointer.y),
            false,
        );
        self.seeker.ask(Wanted::Hosts);
        self.look_for_layouts();
    }

    fn show_a_menu(&mut self, groups: Vec<Vec<Item>>, at: (f32, f32), is_by_keys: bool) {
        let menu = Menu::of(groups, at);

        self.menu = if is_by_keys {
            menu.map(Menu::led_by_keys)
        } else {
            menu
        };
        self.pointer.forget();
        self.is_stale = true;
        self.is_urgent = true;
    }

    pub(super) fn leave_the_menu(&mut self) {
        self.menu_awaited = None;

        if self.menu.take().is_some() {
            self.is_stale = true;
            self.is_urgent = true;
        }
    }

    pub(super) fn type_in_the_menu(&mut self, event: &KeyEvent) -> bool {
        if matches!(event.key, Key::Held(_)) || event.stroke == Stroke::Release {
            return false;
        }

        self.menu_awaited = None;

        let window = self.layout.room.window;

        let Some(menu) = &mut self.menu else {
            return false;
        };
        let picked = menu.typed(event, window, &self.measure);

        self.take_a_deed(picked);
        true
    }

    pub(super) fn point_at_the_menu(&mut self) {
        let window = self.layout.room.window;
        let (x, y) = (self.pointer.x, self.pointer.y);

        if let Some(menu) = &mut self.menu {
            self.is_stale |= menu.point(x, y, window, &self.measure);
        }
    }

    pub(super) fn press_the_menu(&mut self, button: PointerButton) -> bool {
        self.menu_awaited = None;

        let window = self.layout.room.window;
        let (x, y) = (self.pointer.x, self.pointer.y);

        let Some(menu) = &mut self.menu else {
            return false;
        };
        let picked = menu.pressed(x, y, window, &self.measure);
        let opens_another = picked == Picked::Left && button == PointerButton::Right;

        self.take_a_deed(picked);
        !opens_another
    }

    pub(super) fn release_the_menu(&mut self) -> bool {
        let window = self.layout.room.window;
        let (x, y) = (self.pointer.x, self.pointer.y);

        let Some(menu) = &mut self.menu else {
            return false;
        };
        let picked = menu.released(x, y, window, &self.measure);

        self.take_a_deed(picked);
        true
    }

    pub(super) fn scroll_the_menu(&mut self, by: f32) -> bool {
        let window = self.layout.room.window;
        let at = (self.pointer.x, self.pointer.y);

        let Some(menu) = &mut self.menu else {
            return false;
        };

        menu.scroll(by, at, window, &self.measure);
        self.is_stale = true;
        true
    }

    fn take_a_deed(&mut self, picked: Picked<Deed>) {
        self.is_stale = true;

        match picked {
            Picked::Nothing | Picked::Moved => {}
            Picked::Left => self.leave_the_menu(),

            Picked::Taken(deed) => {
                self.leave_the_menu();
                self.do_a_deed(deed);
                self.point();
            }
        }
    }

    fn do_a_deed(&mut self, deed: Deed) {
        match deed {
            Deed::Do(action) => self.perform(action, false),
            Deed::Open(thing) => self.open_a_thing(thing),
            Deed::CopyThing(thing) => self.copy_a_thing(&thing),

            Deed::OpenFolder(folder) => {
                started_beside(&by_the_desktop(folder.as_os_str()), None);
            }

            Deed::CopyPath(path) => {
                let path = path.to_string_lossy();

                self.window.copy(Clipboard::Clipboard, &path);
                self.say_briefly(&format!("Copied {path}"));
            }

            Deed::LookUp(address) => {
                started_beside(&by_the_desktop(OsStr::new(&address)), None);
            }

            Deed::Download(path) => self.fetch(&path),
            Deed::BrowseThere => self.browse_there(),
            Deed::RunAgain(line) => self.run_again(line),
            Deed::Change(change) => self.make(&change),

            Deed::CopyCommand(line) => {
                self.copy_an_output(|terminal| {
                    terminal.command_of_the_output_at(line).map(str::to_owned)
                });
            }

            Deed::CopyBoth(line) => {
                self.copy_an_output(|terminal| {
                    let command = terminal.command_of_the_output_at(line)?;
                    let output = terminal.text_of_the_output_at(line).unwrap_or_default();

                    Some(as_markdown(command, &output))
                });
            }

            Deed::CopyOutput(line) => {
                self.copy_an_output(|terminal| terminal.text_of_the_output_at(line));
            }

            Deed::SelectOutput(line) => {
                self.select_an_output(|terminal| terminal.select_the_output_at(line));
            }

            Deed::EditOutput(line) => self.edit_scrollback(WhatToCopy::OutputAt(line)),
            Deed::OpenLayout(name) => self.open_a_layout(&name),
            Deed::SaveLayout => self.name_a_layout(),
            Deed::Connect(host) => self.connect_to(Connection::to(&host), None),
            Deed::Name(tab) => self.open_naming(tab),

            Deed::OpenAnother(tab) => {
                self.leave_the_settings();
                self.focus(tab);

                match self.connection_of(self.focused_pane()) {
                    Ok(connection) => self.connect(connection, None),
                    Err(_) => self.open_tab(),
                }
            }

            Deed::GiveAWindow(tab) => {
                if self.tabs.open().len() > 1
                    && let Some(moved) = self.take_out(tab)
                {
                    self.open_beside(Box::new(moved), None);
                    self.is_stale = true;
                }
            }

            Deed::Close(tab) => self.ask_to_close(tab),
            Deed::CloseTheOthers(tab) => self.close_all_but(tab, 0),

            Deed::CloseWhatIsAfter(tab) => {
                if let Some(place) = self.tabs.place_of(tab) {
                    self.close_all_but(tab, place);
                }
            }
        }
    }

    fn run_again(&mut self, line: u64) {
        let Some(shell) = self.shell() else {
            return;
        };

        let command = {
            let mut terminal = shell.terminal();

            let command = terminal.command_of_the_output_at(line).map(str::to_owned);

            if !terminal.is_at_a_prompt() {
                return;
            }

            terminal.show_the_end();
            command
        };

        self.leave_the_search();
        self.stage.touched(shell.pane);

        if let Some(command) = command {
            self.paste_into_one(shell.pane, &command);
        }
    }

    fn close_all_but(&mut self, kept: TabId, from: usize) {
        if self.tabs.place_of(kept).is_none() {
            return;
        }

        let others: Vec<TabId> = self
            .tabs
            .open()
            .iter()
            .skip(from)
            .map(|tab| tab.id)
            .filter(|tab| *tab != kept)
            .collect();

        if others.contains(&self.tabs.focused().id) {
            self.focus(kept);
        }

        self.ask_to_close_several(others);
    }

    pub(super) fn copy_or_paste(&mut self) {
        let Some(shell) = self.shell() else {
            return;
        };

        if shell.terminal().selected_text().is_none() {
            self.paste_from(Clipboard::Clipboard);
            return;
        }

        self.copy(Clipboard::Clipboard);
        shell.terminal().select_nothing();
        self.stage.touched(shell.pane);
    }
}

fn items_of(thing: Thing) -> Vec<Offered> {
    let shown = shortened(&laid_bare(&thing.link.address));
    let copies = |text: &str| offered(MenuItem::CopyIt, text, Deed::CopyThing(thing.clone()));
    let opens = |text: String| offered(MenuItem::OpenIt, text, Deed::Open(thing.clone()));

    match &thing.opens {
        Opens::Nothing => vec![copies(&format!("Copy {shown}"))],
        Opens::Address => vec![opens("Open the link".to_owned()), copies("Copy the link")],

        Opens::Host => vec![
            opens(format!("Connect to {shown}")),
            copies("Copy the address"),
        ],

        Opens::Path(spot) => {
            let name = spot.path.file_name().map_or_else(
                || shown.clone(),
                |name| shortened(&laid_bare(&name.to_string_lossy())),
            );
            let within = spot.path.parent().map(|folder| {
                offered(
                    MenuItem::ShowInFolder,
                    MenuItem::ShowInFolder.label(),
                    Deed::OpenFolder(folder.to_path_buf()),
                )
            });

            std::iter::once(opens(format!("Open {name}")))
                .chain([offered(
                    MenuItem::CopyIt,
                    "Copy its whole path",
                    Deed::CopyPath(spot.path.clone()),
                )])
                .chain(within)
                .collect()
        }
    }
}

impl Output {
    fn items(self) -> Vec<Offered> {
        let Self { line, .. } = self;
        let of_the_last = |text: &str| {
            if self.is_the_last {
                text.replace("this", "the last")
            } else {
                text.to_owned()
            }
        };
        let of = |kind: MenuItem, means: Deed| offered(kind, of_the_last(kind.label()), means);
        let mut items = Vec::new();

        if self.has_its_command && self.can_run_again {
            let text = if self.is_the_last {
                "Run the last command again"
            } else {
                MenuItem::RunAgain.label()
            };

            items.push(offered(MenuItem::RunAgain, text, Deed::RunAgain(line)));
        }

        if self.has_its_command {
            let text = if self.is_the_last {
                "Copy the last command"
            } else {
                MenuItem::CopyCommand.label()
            };

            items.push(offered(
                MenuItem::CopyCommand,
                text,
                Deed::CopyCommand(line),
            ));
        }

        items.push(of(MenuItem::CopyOutput, Deed::CopyOutput(line)));

        if self.has_its_command {
            items.push(of(MenuItem::CopyBoth, Deed::CopyBoth(line)));
        }

        items.push(of(MenuItem::SelectOutput, Deed::SelectOutput(line)));
        items.push(of(MenuItem::EditOutput, Deed::EditOutput(line)));
        items
    }
}

fn items_of_a_folder(folder: PathBuf) -> Vec<Offered> {
    let of = |kind: MenuItem, means: Deed| offered(kind, kind.label(), means);

    vec![
        of(MenuItem::OpenFolder, Deed::OpenFolder(folder.clone())),
        of(MenuItem::CopyFolder, Deed::CopyPath(folder)),
    ]
}

fn as_markdown(command: &str, output: &str) -> String {
    let longest = |text: &str| {
        text.split(|letter| letter != '`')
            .map(str::len)
            .max()
            .unwrap_or(0)
    };
    let fence = "`".repeat(longest(command).max(longest(output)).max(2) + 1);
    let output = output.trim_end();
    let parted = if output.is_empty() { "" } else { "\n" };

    format!("{fence}console\n$ {command}{parted}{output}\n{fence}\n")
}

fn looks_like_a_path(text: &str) -> bool {
    let inner = text.trim_end_matches('.');

    text.len() > 1 && !text.contains("://") && (inner.contains('/') || inner.contains('.'))
}

fn in_a_row(text: &str) -> String {
    text.split_whitespace().collect::<Vec<&str>>().join(" ")
}

pub(super) fn shortened(text: &str) -> String {
    if text.chars().count() <= LONGEST_SHOWN {
        return text.to_owned();
    }

    let start: String = text.chars().take(LONGEST_SHOWN - 1).collect();

    format!("{}…", start.trim_end())
}

fn address_to_look_up(place: &str, words: &str) -> Option<String> {
    const PUT_IN: &str = "{}";

    let is_of_the_web = ["https://", "http://"]
        .iter()
        .any(|scheme| place.starts_with(scheme));

    if !is_of_the_web || !place.contains(PUT_IN) {
        return None;
    }

    let mut escaped = String::with_capacity(words.len());

    for byte in words.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            escaped.push(char::from(byte));
        } else {
            escaped.push_str(&format!("%{byte:02X}"));
        }
    }

    Some(place.replace(PUT_IN, &escaped))
}

#[cfg(test)]
mod tests {
    use super::{LONGEST_SHOWN, address_to_look_up, as_markdown, in_a_row, shortened};

    #[test]
    fn what_is_looked_up_cannot_leave_its_place_in_the_address() {
        let place = "https://example.org/?q={}&x=1";

        assert_eq!(
            address_to_look_up(place, "a b&c=/é#").as_deref(),
            Some("https://example.org/?q=a%20b%26c%3D%2F%C3%A9%23&x=1")
        );

        for unusable in ["", "https://example.org/", "file:///{}", "--help {}"] {
            assert_eq!(address_to_look_up(unusable, "a"), None, "{unusable}");
        }
    }

    #[test]
    fn a_long_selection_is_told_in_a_short_row() {
        assert_eq!(in_a_row(" a\n\n  b\tc "), "a b c");
        assert_eq!(shortened("short"), "short");
        assert_eq!(shortened(&"漢".repeat(80)).chars().count(), LONGEST_SHOWN);
    }

    #[test]
    fn markdown_is_fenced_by_more_than_what_it_holds() {
        assert_eq!(
            as_markdown("make", "done\n"),
            "```console\n$ make\ndone\n```\n"
        );
        assert_eq!(
            as_markdown("cat a.md", "```rust\n```"),
            "````console\n$ cat a.md\n```rust\n```\n````\n"
        );
        assert_eq!(as_markdown("true", ""), "```console\n$ true\n```\n");
    }
}
