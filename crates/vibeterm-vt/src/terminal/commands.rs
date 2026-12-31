use std::{ffi::OsString, os::unix::ffi::OsStringExt, path::PathBuf, str, sync::Arc};

use vibeterm_core::NamedPointer;
use vibeterm_image::base64;

use super::Terminal;
use crate::{
    Clipboard, Event, Folder, Link, Notification, Occasion, Progress, Urgency,
    colours::{read, told},
};

const LONGEST_TITLE: usize = 1024;
const LONGEST_NOTIFICATION: usize = 8192;
const LONGEST_ADDRESS: usize = 4096;
const LONGEST_NAME_SAID_BACK: usize = 64;
const LONGEST_ID_OF_A_LINK: usize = 256;
const MOST_POINTER_QUERIES: usize = 256;
const GIVES_THE_POINTER_BACK: &str = "default";
const CONEMU_COMMANDS: std::ops::RangeInclusive<u8> = 1..=12;
const WHAT_NOTIFICATIONS_CAN: &str =
    "a=focus,report:c=1:o=always,unfocused,invisible:p=title,body,close,?:u=0,1,2";

impl Terminal {
    pub(super) fn do_system_command(&mut self, command: &[u8], ended_by_bell: bool) {
        let (number, rest) = cut(command, b';');
        let Some(number) = str::from_utf8(number)
            .ok()
            .and_then(|number| number.parse::<u16>().ok())
        else {
            return;
        };
        let ending = if ended_by_bell { "\x07" } else { "\x1b\\" };
        let text = || String::from_utf8_lossy(rest).into_owned();

        match number {
            0 | 2 => {
                self.title = shown(&text(), LONGEST_TITLE);

                let title = self.title.clone();

                self.tell(Event::Titled(title));
            }

            4 => self.set_or_tell_indexed(&text(), ending),
            7 => self.go_to_folder(rest),
            8 => self.open_link(&text()),
            9 => self.notify_or_progress(&text()),
            10..=12 | 17 | 19 => self.set_or_tell_named(number, &text(), ending),
            21 => self.set_or_tell_keyed(&text(), ending),
            22 => self.set_or_tell_pointer(&text(), ending),
            52 => self.copy(rest),
            99 => self.notify(rest, ending),
            104 => self.forget_indexed(&text()),

            110 => {
                self.said.foreground = None;
                self.colour_again();
            }

            111 => {
                self.said.background = None;
                self.colour_again();
            }

            112 => {
                self.said.cursor = None;
                self.colour_again();
            }

            117 => {
                self.said.selection_background = None;
                self.colour_again();
            }

            119 => {
                self.said.selection_foreground = None;
                self.colour_again();
            }

            133 => self.mark_the_shells_step(&text()),
            1337 => self.do_what_iterm_does(rest, ending),
            7501 => self.take_status(rest, ending),

            777 => {
                if let Some(said) = text().strip_prefix("notify;") {
                    let (title, body) = said.split_once(';').unwrap_or((said, ""));

                    self.tell_simply(title, body);
                }
            }

            30001 => self.push_colour_slot(0),
            30101 => self.pop_colour_slot(0),

            _ => {}
        }
    }

    fn set_or_tell_indexed(&mut self, text: &str, ending: &str) {
        let mut parts = text.split(';');

        while let (Some(index), Some(said)) = (parts.next(), parts.next()) {
            let Ok(index) = index.parse::<u8>() else {
                continue;
            };

            if said == "?" {
                let colour = told(self.colours.indexed[usize::from(index)]);

                self.reply(&format!("\x1b]4;{index};{colour}{ending}"));
            } else if let Some(colour) = read(said) {
                self.said.indexed.insert(index, colour);
                self.colour_again();
            }
        }
    }

    fn set_or_tell_named(&mut self, first: u16, text: &str, ending: &str) {
        for (number, said) in (first..=19).zip(text.split(';')) {
            let colour = match number {
                10 => Some(self.colours.foreground),
                11 => Some(self.colours.background),
                12 => Some(self.colours.cursor),
                17 => Some(self.colours.selection_background),
                19 => self.colours.selection_foreground,
                _ => continue,
            };

            if said == "?" {
                if let Some(colour) = colour {
                    self.reply(&format!("\x1b]{number};{}{ending}", told(colour)));
                }
            } else if let Some(colour) = read(said) {
                let place = match number {
                    10 => &mut self.said.foreground,
                    11 => &mut self.said.background,
                    12 => &mut self.said.cursor,
                    17 => &mut self.said.selection_background,
                    _ => &mut self.said.selection_foreground,
                };

                *place = Some(colour);
                self.colour_again();
            }
        }
    }

    fn set_or_tell_keyed(&mut self, text: &str, ending: &str) {
        let mut answers = String::new();

        for part in text.split(';').filter(|part| !part.is_empty()) {
            let (key, said) = match part.split_once('=') {
                Some((key, said)) => (key, Some(said)),
                None => (part, None),
            };
            let index = key.parse::<u8>().ok();

            let known = match (key, index) {
                ("foreground", _) => {
                    Some((&mut self.said.foreground, Some(self.colours.foreground)))
                }

                ("background", _) => {
                    Some((&mut self.said.background, Some(self.colours.background)))
                }

                ("cursor", _) => Some((&mut self.said.cursor, Some(self.colours.cursor))),
                ("selection_background", _) => Some((
                    &mut self.said.selection_background,
                    Some(self.colours.selection_background),
                )),
                ("selection_foreground", _) => Some((
                    &mut self.said.selection_foreground,
                    self.colours.selection_foreground,
                )),
                _ => None,
            };

            match (said, known, index) {
                (Some("?"), Some((_, Some(now))), _) => {
                    answers.push_str(&format!(";{key}={}", told(now)));
                }

                (Some("?"), Some((_, None)), _) => {
                    answers.push_str(&format!(";{key}="));
                }

                (Some("?"), None, Some(index)) => {
                    let now = self.colours.indexed[usize::from(index)];

                    answers.push_str(&format!(";{key}={}", told(now)));
                }

                (Some("?"), None, None) if can_be_said_back(key) => {
                    answers.push_str(&format!(";{key}=?"));
                }

                (None | Some(""), Some((place, _)), _) => {
                    *place = None;
                    self.colour_again();
                }

                (Some(spec), Some((place, _)), _) => {
                    if let Some(colour) = read(spec) {
                        *place = Some(colour);
                        self.colour_again();
                    }
                }

                (None | Some(""), None, Some(index)) => {
                    self.said.indexed.remove(&index);
                    self.colour_again();
                }

                (Some(spec), None, Some(index)) => {
                    if let Some(colour) = read(spec) {
                        self.said.indexed.insert(index, colour);
                        self.colour_again();
                    }
                }

                (_, None, None) => {}
            }
        }

        if !answers.is_empty() {
            self.reply(&format!("\x1b]21{answers}{ending}"));
        }
    }

    fn set_or_tell_pointer(&mut self, text: &str, ending: &str) {
        let before = self.screen().pointer();

        if let Some(asked) = text.strip_prefix('?') {
            let current = before.map_or("0", NamedPointer::name);
            let mut answers = String::new();

            for (place, name) in asked.split(',').take(MOST_POINTER_QUERIES).enumerate() {
                if place > 0 {
                    answers.push(',');
                }

                let answer = match name {
                    "__current__" => current,
                    "__default__" => NamedPointer::Text.name(),
                    "__grabbed__" => NamedPointer::Default.name(),
                    _ if NamedPointer::named(name).is_some() => "1",
                    _ => "0",
                };

                answers.push_str(answer);
            }

            self.reply(&format!("\x1b]22;{answers}{ending}"));
            return;
        }

        if text.starts_with('<') {
            self.screen_mut().pop_pointer();
        } else if let Some(pushed) = text.strip_prefix('>') {
            for name in pushed.split(',').filter(|name| !name.is_empty()) {
                if let Some(pointer) = NamedPointer::named(name) {
                    self.screen_mut().push_pointer(pointer);
                }
            }
        } else if text == GIVES_THE_POINTER_BACK {
            self.screen_mut().set_pointer(None);
        } else {
            let set = text.strip_prefix('=').unwrap_or(text);

            for name in set.split(',') {
                if name.is_empty() {
                    self.screen_mut().set_pointer(None);
                } else if let Some(pointer) = NamedPointer::named(name) {
                    self.screen_mut().set_pointer(Some(pointer));
                }
            }
        }

        let after = self.screen().pointer();

        if after != before {
            self.tell(Event::Pointed(after));
        }
    }

    fn forget_indexed(&mut self, text: &str) {
        if text.is_empty() {
            self.said.indexed.clear();
        } else {
            for index in text.split(';').filter_map(|index| index.parse().ok()) {
                self.said.indexed.remove(&index);
            }
        }

        self.colour_again();
    }

    fn go_to_folder(&mut self, address: &[u8]) {
        let Some(rest) = address.strip_prefix(b"file://") else {
            return;
        };

        let Some(path_start) = rest.iter().position(|byte| *byte == b'/') else {
            return;
        };

        let (host, path) = rest.split_at(path_start);

        let folder = Folder {
            host: String::from_utf8_lossy(host).into_owned(),
            path: PathBuf::from(OsString::from_vec(without_percents(path))),
        };

        self.folder = Some(folder);
    }

    pub(super) fn go_to_path(&mut self, path: &[u8]) {
        self.folder = Some(Folder {
            host: String::new(),
            path: PathBuf::from(OsString::from_vec(path.to_vec())),
        });
    }

    fn open_link(&mut self, text: &str) {
        let (parameters, address) = text.split_once(';').unwrap_or((text, ""));
        let is_one = !address.is_empty()
            && address.len() <= LONGEST_ADDRESS
            && !address.chars().any(char::is_control);

        let id = parameters
            .split(':')
            .find_map(|parameter| parameter.strip_prefix("id="))
            .filter(|id| id.len() <= LONGEST_ID_OF_A_LINK)
            .map(str::to_owned);

        self.screen_mut().cursor.pen.link = is_one.then(|| {
            Arc::new(Link {
                id,
                address: address.to_owned(),
            })
        });
    }

    fn notify_or_progress(&mut self, text: &str) {
        let (first, rest) = text.split_once(';').unwrap_or((text, ""));
        let command = first
            .parse::<u8>()
            .ok()
            .filter(|command| CONEMU_COMMANDS.contains(command));

        match command {
            Some(4) => {
                let mut parts = rest.split(';');

                let state = parts.next().unwrap_or_default();
                let percent = parts
                    .next()
                    .and_then(|percent| percent.parse::<u8>().ok())
                    .map(|percent| percent.min(100));

                let progress = match state {
                    "0" => Progress::None,
                    "1" => Progress::Percent(percent.unwrap_or(0)),
                    "2" => Progress::Failed(percent.unwrap_or(100)),
                    "3" => Progress::Going,
                    "4" => Progress::Paused(percent.unwrap_or(100)),
                    _ => return,
                };

                self.progress_to(progress);
            }

            Some(_) if text.contains(';') => {}
            _ => self.tell_simply("", text),
        }
    }

    fn tell_simply(&mut self, title: &str, body: &str) {
        let notification = Notification {
            title: shown(title, LONGEST_NOTIFICATION),
            body: shown(body, LONGEST_NOTIFICATION),
            occasion: Occasion::WhenUnfocused,
            ..Notification::default()
        };

        if !notification.title.is_empty() || !notification.body.is_empty() {
            self.tell(Event::Notified(notification));
        }
    }

    fn notify(&mut self, rest: &[u8], ending: &str) {
        let (metadata, payload) = cut(rest, b';');
        let metadata = String::from_utf8_lossy(metadata).into_owned();
        let said = |wanted: &str| {
            metadata
                .split(':')
                .filter_map(|pair| pair.split_once('='))
                .find(|(key, _)| *key == wanted)
                .map(|(_, value)| value)
        };

        let id = said("i")
            .map(|id| {
                id.chars()
                    .filter(|letter| letter.is_ascii_alphanumeric() || "-_+.".contains(*letter))
                    .collect::<String>()
            })
            .filter(|id| !id.is_empty());

        let what = said("p").unwrap_or("title");

        if what == "?" {
            let id = id.map_or_else(String::new, |id| format!("i={id}:"));

            self.reply(&format!("\x1b]99;{id}p=?;{WHAT_NOTIFICATIONS_CAN}{ending}"));

            return;
        }

        if what == "close" {
            if let Some(id) = id {
                self.tell(Event::NotificationClosed { id });
            }

            return;
        }

        let key = id.clone().unwrap_or_default();
        let mut notification = match self.notification.take() {
            Some((of, notification)) if of == key => notification,

            _ => Notification {
                id,
                ..Notification::default()
            },
        };

        if let Some(urgency) = said("u") {
            notification.urgency = match urgency {
                "0" => Urgency::Low,
                "2" => Urgency::Critical,
                _ => Urgency::Normal,
            };
        }

        if let Some(occasion) = said("o") {
            notification.occasion = match occasion {
                "unfocused" => Occasion::WhenUnfocused,
                "invisible" => Occasion::WhenUnseen,
                _ => Occasion::Always,
            };
        }

        if let Some(actions) = said("a") {
            notification.is_reported_when_pressed = actions
                .split(',')
                .any(|action| action.trim_start_matches('+') == "report");
        }

        if let Some(closed) = said("c") {
            notification.is_reported_when_closed = closed == "1";
        }

        let decoded = if said("e") == Some("1") {
            base64::decoded(payload).unwrap_or_default()
        } else {
            payload.to_vec()
        };

        let place = match what {
            "title" => Some(&mut notification.title),
            "body" => Some(&mut notification.body),
            _ => None,
        };

        if let Some(place) = place {
            let left = LONGEST_NOTIFICATION.saturating_sub(place.len());

            place.push_str(&shown(&String::from_utf8_lossy(&decoded), left));
        }

        if said("d") == Some("0") {
            self.notification = Some((key, notification));
        } else if !notification.title.is_empty() || !notification.body.is_empty() {
            self.tell(Event::Notified(notification));
        }
    }

    fn copy(&mut self, rest: &[u8]) {
        let (targets, text) = cut(rest, b';');

        if text == b"?" {
            return;
        }

        let Ok(text) = base64::decoded(text) else {
            return;
        };
        let text = String::from_utf8_lossy(&text).into_owned();

        let is_primary = targets.iter().any(|target| matches!(target, b'p' | b's'));
        let is_clipboard = targets.is_empty() || targets.contains(&b'c');

        if is_primary {
            self.tell(Event::Copied {
                to: Clipboard::Primary,
                text: text.clone(),
            });
        }

        if is_clipboard {
            self.tell(Event::Copied {
                to: Clipboard::Clipboard,
                text,
            });
        }
    }
}

fn can_be_said_back(name: &str) -> bool {
    name.len() <= LONGEST_NAME_SAID_BACK
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn cut(bytes: &[u8], at: u8) -> (&[u8], &[u8]) {
    match bytes.iter().position(|byte| *byte == at) {
        Some(place) => (&bytes[..place], &bytes[place + 1..]),
        None => (bytes, &[]),
    }
}

pub(super) fn shown(text: &str, most: usize) -> String {
    let mut shown: String = text
        .chars()
        .map(|letter| if letter == '\n' { ' ' } else { letter })
        .filter(|letter| !letter.is_control())
        .collect();

    if shown.len() > most {
        let end = (0..=most)
            .rev()
            .find(|place| shown.is_char_boundary(*place))
            .unwrap_or(0);

        shown.truncate(end);
    }

    shown
}

pub(super) fn without_percents(path: &[u8]) -> Vec<u8> {
    let digit = |byte: Option<&u8>| char::from(*byte?).to_digit(16);

    let mut decoded = Vec::with_capacity(path.len());
    let mut place = 0;

    while let Some(byte) = path.get(place) {
        let escaped = digit(path.get(place + 1)).zip(digit(path.get(place + 2)));

        match escaped {
            Some((high, low)) if *byte == b'%' => {
                decoded.push((high << 4 | low) as u8);
                place += 3;
            }

            _ => {
                decoded.push(*byte);
                place += 1;
            }
        }
    }

    decoded
}
