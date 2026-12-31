use std::{collections::BTreeMap, path::Path, thread, time::Duration};

use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry::{self, WlRegistry},
};
use wayland_protocols_plasma::{
    fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput,
    plasma_window_management::client::{
        org_kde_plasma_window::{self, OrgKdePlasmaWindow},
        org_kde_plasma_window_management::{self, OrgKdePlasmaWindowManagement},
    },
};

const LEFT_BUTTON: u32 = 0x110;
const RIGHT_BUTTON: u32 = 0x111;
const MIDDLE_BUTTON: u32 = 0x112;
const ACTIVE: u32 = 1;
const PLAIN: &str = "`1234567890-=[]\\;',./";
const SHIFTED: &str = "~!@#$%^&*()_+{}|:\"<>?";
const CODES: [(&str, u32); 70] = [
    ("escape", 1),
    ("1", 2),
    ("2", 3),
    ("3", 4),
    ("4", 5),
    ("5", 6),
    ("6", 7),
    ("7", 8),
    ("8", 9),
    ("9", 10),
    ("0", 11),
    ("-", 12),
    ("=", 13),
    ("backspace", 14),
    ("tab", 15),
    ("q", 16),
    ("w", 17),
    ("e", 18),
    ("r", 19),
    ("t", 20),
    ("y", 21),
    ("u", 22),
    ("i", 23),
    ("o", 24),
    ("p", 25),
    ("[", 26),
    ("]", 27),
    ("enter", 28),
    ("ctrl", 29),
    ("a", 30),
    ("s", 31),
    ("d", 32),
    ("f", 33),
    ("g", 34),
    ("h", 35),
    ("j", 36),
    ("k", 37),
    ("l", 38),
    (";", 39),
    ("'", 40),
    ("`", 41),
    ("shift", 42),
    ("\\", 43),
    ("z", 44),
    ("x", 45),
    ("c", 46),
    ("v", 47),
    ("b", 48),
    ("n", 49),
    ("m", 50),
    (",", 51),
    (".", 52),
    ("/", 53),
    ("alt", 56),
    (" ", 57),
    ("f11", 87),
    ("home", 102),
    ("up", 103),
    ("page-up", 104),
    ("left", 105),
    ("right", 106),
    ("end", 107),
    ("down", 108),
    ("page-down", 109),
    ("insert", 110),
    ("delete", 111),
    ("super", 125),
    ("menu", 127),
    ("f12", 88),
    ("f10", 68),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Frame {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Default)]
struct Seen {
    frames: BTreeMap<u32, Frame>,
    titles: BTreeMap<u32, String>,
    active: Option<u32>,
}

pub struct Hands {
    queue: EventQueue<Seen>,
    input: OrgKdeKwinFakeInput,
    seen: Seen,
    pub can_carry_windows: bool,
}

impl Dispatch<WlRegistry, GlobalListContents> for Seen {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for Seen {
    fn event(
        _: &mut Self,
        windows: &OrgKdePlasmaWindowManagement,
        event: org_kde_plasma_window_management::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let org_kde_plasma_window_management::Event::WindowWithUuid { id, uuid } = event {
            windows.get_window_by_uuid(uuid, queue, id);
        }
    }
}

impl Dispatch<OrgKdePlasmaWindow, u32> for Seen {
    fn event(
        seen: &mut Self,
        window: &OrgKdePlasmaWindow,
        event: org_kde_plasma_window::Event,
        id: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            org_kde_plasma_window::Event::Geometry {
                x,
                y,
                width,
                height,
            } => {
                let frame = Frame {
                    x,
                    y,
                    width: width as i32,
                    height: height as i32,
                };

                seen.frames.insert(*id, frame);
            }

            org_kde_plasma_window::Event::StateChanged { flags } => {
                if flags & ACTIVE != 0 {
                    seen.active = Some(*id);
                } else if seen.active == Some(*id) {
                    seen.active = None;
                }
            }

            org_kde_plasma_window::Event::TitleChanged { title } => {
                seen.titles.insert(*id, title);
            }

            org_kde_plasma_window::Event::Unmapped => {
                seen.frames.remove(id);
                seen.titles.remove(id);
                window.destroy();
            }

            _ => {}
        }
    }
}

delegate_noop!(Seen: ignore OrgKdeKwinFakeInput);

impl Hands {
    pub fn laid_on(socket: &Path) -> Option<Self> {
        let stream = std::os::unix::net::UnixStream::connect(socket).ok()?;
        let connection = Connection::from_socket(stream).ok()?;
        let (globals, queue) = registry_queue_init(&connection).ok()?;

        let input: OrgKdeKwinFakeInput = globals.bind(&queue.handle(), 4..=4, ()).ok()?;
        let _: OrgKdePlasmaWindowManagement = globals.bind(&queue.handle(), 13..=16, ()).ok()?;

        let can_carry_windows = globals.contents().with_list(|globals| {
            globals
                .iter()
                .any(|global| global.interface == "xdg_toplevel_drag_manager_v1")
        });

        input.authenticate("vibeterm".to_owned(), "its tests".to_owned());

        Some(Self {
            queue,
            input,
            seen: Seen::default(),
            can_carry_windows,
        })
    }

    pub fn frames(&mut self) -> Vec<Frame> {
        self.settle();
        self.seen.frames.values().copied().collect()
    }

    pub fn titles(&mut self) -> Vec<String> {
        self.settle();
        self.seen.titles.values().cloned().collect()
    }

    pub fn has_an_active_window(&mut self) -> bool {
        self.settle();
        self.seen
            .active
            .is_some_and(|active| self.seen.frames.contains_key(&active))
    }

    pub fn say(&mut self, text: &str) {
        for letter in text.chars() {
            if letter == '\n' {
                self.strike("enter");
                continue;
            }

            let place = SHIFTED.find(letter);
            let plain = place.map_or(letter.to_ascii_lowercase(), |place| {
                char::from(PLAIN.as_bytes()[place])
            });

            if place.is_some() || letter.is_ascii_uppercase() {
                self.strike(&format!("shift+{plain}"));
            } else {
                self.strike(&plain.to_string());
            }
        }
    }

    pub fn strike(&mut self, chord: &str) {
        let codes: Vec<u32> = chord.split('+').map(code_of).collect();

        for code in &codes {
            self.input.keyboard_key(*code, 1);
        }

        for code in codes.iter().rev() {
            self.input.keyboard_key(*code, 0);
        }

        self.settle();
    }

    pub fn point_at(&mut self, x: i32, y: i32) {
        self.input
            .pointer_motion_absolute(f64::from(x), f64::from(y));
        self.settle();
    }

    pub fn press(&mut self) {
        self.input.button(LEFT_BUTTON, 1);
        self.settle();
    }

    pub fn release(&mut self) {
        self.input.button(LEFT_BUTTON, 0);
        self.settle();
    }

    pub fn click(&mut self) {
        self.press();
        self.release();
    }

    pub fn press_right(&mut self) {
        self.input.button(RIGHT_BUTTON, 1);
        self.settle();
    }

    pub fn release_right(&mut self) {
        self.input.button(RIGHT_BUTTON, 0);
        self.settle();
    }

    pub fn click_right(&mut self) {
        self.press_right();
        self.release_right();
    }

    pub fn press_middle(&mut self) {
        self.input.button(MIDDLE_BUTTON, 1);
        self.settle();
    }

    pub fn release_middle(&mut self) {
        self.input.button(MIDDLE_BUTTON, 0);
        self.settle();
    }

    pub fn click_middle(&mut self) {
        self.press_middle();
        self.release_middle();
    }

    pub fn wheel(&mut self, by: f64) {
        self.input.axis(0, by);
        self.settle();
    }

    pub fn tap(&mut self, x: i32, y: i32) {
        self.input.touch_down(0, f64::from(x), f64::from(y));
        self.input.touch_frame();
        self.settle();
        self.input.touch_up(0);
        self.input.touch_frame();
        self.settle();
    }

    pub fn touch_drag(&mut self, from: (i32, i32), to: (i32, i32)) {
        const STEPS: i32 = 12;

        self.input
            .touch_down(0, f64::from(from.0), f64::from(from.1));
        self.input.touch_frame();
        self.settle();

        for step in 1..=STEPS {
            self.input.touch_motion(
                0,
                f64::from(from.0 + (to.0 - from.0) * step / STEPS),
                f64::from(from.1 + (to.1 - from.1) * step / STEPS),
            );
            self.input.touch_frame();
            self.settle();
        }

        self.input.touch_up(0);
        self.input.touch_frame();
        self.settle();
    }

    pub fn drag(&mut self, from: (i32, i32), to: (i32, i32)) {
        const STEPS: i32 = 12;

        self.point_at(from.0, from.1);
        self.press();

        for step in 1..=STEPS {
            self.point_at(
                from.0 + (to.0 - from.0) * step / STEPS,
                from.1 + (to.1 - from.1) * step / STEPS,
            );
        }

        thread::sleep(Duration::from_millis(300));
        self.release();
    }

    fn settle(&mut self) {
        self.queue.roundtrip(&mut self.seen).unwrap();
        thread::sleep(Duration::from_millis(8));
    }
}

fn code_of(name: &str) -> u32 {
    CODES
        .iter()
        .find(|(known, _)| *known == name)
        .map(|(_, code)| *code)
        .unwrap()
}
