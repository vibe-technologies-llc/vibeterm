use std::{
    env,
    sync::mpsc::{Receiver, channel},
};

use kbvm::{
    Components, GroupIndex, Keycode, Keysym, ModifierMask,
    lookup::LookupTable,
    syms,
    xkb::{
        Context, Keymap,
        compose::{ComposeTable, FeedResult, State},
        diagnostic::{Diagnostic, DiagnosticHandler},
    },
};
use vibeterm_core::{Held, Key, KeyEvent, Keypad, Media, Modifiers, Stroke};

const SHIFT: u32 = 1;
const CAPS_LOCK: u32 = 1 << 1;
const CONTROL: u32 = 1 << 2;
const ALT_UNLESS_SAID: u32 = 1 << 3;
const NUM_LOCK_UNLESS_SAID: u32 = 1 << 4;
const SUPER_UNLESS_SAID: u32 = 1 << 6;
const LOCALE_VARIABLES: [&str; 3] = ["LC_ALL", "LC_CTYPE", "LANG"];
const LOCALE_UNLESS_SAID: &str = "en_US.UTF-8";
const ROWS_OF_A_LATIN_LAYOUT: [(u32, &str); 5] = [
    (2, "1234567890-="),
    (16, "qwertyuiop[]"),
    (30, "asdfghjkl;'`"),
    (43, "\\zxcvbnm,./"),
    (57, " "),
];

#[derive(Clone, Copy, Debug)]
struct Masks {
    alt: u32,
    logo: u32,
    hyper: u32,
    meta: u32,
    num_lock: u32,
}

struct Silent;

impl DiagnosticHandler for Silent {
    fn filter(&self, _: kbvm::xkb::diagnostic::DiagnosticKind, _: bool) -> bool {
        false
    }

    fn handle(&mut self, _: Diagnostic) {}
}

pub type SetTo = fn(Box<dyn FnOnce() + Send>);

#[derive(Clone, Copy, Debug, Default)]
pub struct Weights {
    pub pressed: u32,
    pub latched: u32,
    pub locked: u32,
    pub group: u32,
}

#[derive(Debug)]
pub struct Keys {
    pub set_to: SetTo,
    reading: Option<Receiver<Option<Keyboard>>>,
    read: Option<Keyboard>,
    held: Option<Weights>,
}

#[derive(Debug)]
pub struct Keyboard {
    table: LookupTable,
    masks: Masks,
    held: Components,
    compose: Option<(ComposeTable, State)>,
}

impl Keys {
    pub fn read_by(set_to: SetTo) -> Self {
        Self {
            set_to,
            reading: None,
            read: None,
            held: None,
        }
    }

    pub fn begin_to_read(&mut self, keymap: Vec<u8>) {
        self.read = None;

        let (read, reading) = channel();

        self.reading = Some(reading);
        (self.set_to)(Box::new(move || {
            let _ = read.send(Keyboard::read(&keymap));
        }));
    }

    pub fn once_read(&mut self) -> Option<&mut Keyboard> {
        if let Some(reading) = self.reading.take() {
            self.read = reading.recv().ok().flatten();

            if let (Some(keyboard), Some(held)) = (&mut self.read, self.held) {
                keyboard.hold(held);
            }
        }

        self.read.as_mut()
    }

    pub fn hold(&mut self, held: Weights) -> Option<Modifiers> {
        self.held = Some(held);

        if self.reading.is_some() && held.pressed | held.latched == 0 {
            return None;
        }

        let keyboard = self.once_read()?;

        keyboard.hold(held);
        Some(keyboard.modifiers())
    }

    pub fn forget_what_is_composed(&mut self) {
        if let Some(keyboard) = &mut self.read {
            keyboard.forget_what_is_composed();
        }
    }

    pub fn forget_what_is_held(&mut self) -> bool {
        let had = self
            .read
            .as_ref()
            .is_some_and(|keyboard| keyboard.modifiers() != Modifiers::NONE)
            || self
                .held
                .is_some_and(|held| held.pressed | held.latched | held.locked != 0);

        self.held = None;

        if let Some(keyboard) = &mut self.read {
            keyboard.hold(Weights::default());
        }

        had
    }
}

impl Keyboard {
    pub fn read(keymap: &[u8]) -> Option<Self> {
        let context = Context::default();
        let keymap = context.keymap_from_bytes(Silent, None, keymap).ok()?;
        let locale = LOCALE_VARIABLES
            .iter()
            .find_map(|variable| env::var(variable).ok().filter(|said| !said.is_empty()))
            .unwrap_or_else(|| LOCALE_UNLESS_SAID.to_owned());
        let mut builder = context.compose_table_builder();

        builder.locale(&locale);

        let compose = builder.build(Silent).map(|table| {
            let state = table.create_state();

            (table, state)
        });

        Some(Self {
            masks: Masks::of(&keymap),
            table: keymap.to_builder().build_lookup_table(),
            held: Components::default(),
            compose,
        })
    }

    fn hold(&mut self, held: Weights) {
        let Weights {
            pressed,
            latched,
            locked,
            group,
        } = held;

        self.held.mods_pressed = ModifierMask(pressed);
        self.held.mods_latched = ModifierMask(latched);
        self.held.mods_locked = ModifierMask(locked);
        self.held.group_locked = GroupIndex(group);
        self.held.update_effective();
    }

    pub fn repeats(&self, code: u32) -> bool {
        self.table.repeats(Keycode::from_evdev(code))
    }

    pub fn modifiers(&self) -> Modifiers {
        let held = self.held.mods.0;
        let mut modifiers = Modifiers::NONE;

        for (mask, modifier) in [
            (SHIFT, Modifiers::SHIFT),
            (CAPS_LOCK, Modifiers::CAPS_LOCK),
            (CONTROL, Modifiers::CONTROL),
            (self.masks.alt, Modifiers::ALT),
            (self.masks.logo, Modifiers::SUPER),
            (self.masks.hyper, Modifiers::HYPER),
            (self.masks.meta, Modifiers::META),
            (self.masks.num_lock, Modifiers::NUM_LOCK),
        ] {
            if held & mask != 0 {
                modifiers |= modifier;
            }
        }

        modifiers
    }

    pub fn stroked(&mut self, code: u32, stroke: Stroke) -> Option<KeyEvent> {
        let keycode = Keycode::from_evdev(code);
        let symbol = self.symbol(keycode, self.held.mods)?;

        let bare = self
            .symbol(
                keycode,
                ModifierMask(self.held.mods.0 & self.masks.num_lock),
            )
            .unwrap_or(symbol);

        let is_a_modifier = matches!(key_of(bare).or_else(|| key_of(symbol)), Some(Key::Held(_)));
        let composed = if stroke == Stroke::Release || is_a_modifier {
            None
        } else if self.has_a_chord_modifier() {
            self.forget_what_is_composed();
            None
        } else {
            self.composed(symbol)
        };

        let text = match composed {
            Some(Composed::Text(text)) => {
                let letter = text.chars().next()?;

                return Some(KeyEvent {
                    key: Key::Letter(letter),
                    shifted: None,
                    on_a_latin_layout: None,
                    text,
                    modifiers: Modifiers::NONE,
                    stroke,
                });
            }

            Some(Composed::Nothing) => return None,
            None => symbol.char().filter(|letter| !letter.is_control()),
        };

        let key = key_of(bare).or_else(|| key_of(symbol)).or_else(|| {
            let letter = bare.char().filter(|letter| !letter.is_control())?;

            Some(Key::Letter(letter.to_lowercase().next().unwrap_or(letter)))
        })?;
        let shifted = self
            .symbol(keycode, ModifierMask(SHIFT))
            .and_then(Keysym::char)
            .filter(|letter| !letter.is_control());

        Some(KeyEvent {
            key,
            shifted,
            on_a_latin_layout: latin_letter(code),
            text: text.map(String::from).unwrap_or_default(),
            modifiers: self.modifiers(),
            stroke,
        })
    }

    pub fn forget_what_is_composed(&mut self) {
        if let Some((table, state)) = &mut self.compose {
            *state = table.create_state();
        }
    }

    fn has_a_chord_modifier(&self) -> bool {
        let chord = CONTROL | self.masks.alt | self.masks.logo | self.masks.hyper | self.masks.meta;

        self.held.mods.0 & chord != 0
    }

    fn composed(&mut self, symbol: Keysym) -> Option<Composed> {
        let (table, state) = self.compose.as_mut()?;

        match table.feed(state, symbol)? {
            FeedResult::Pending | FeedResult::Aborted => Some(Composed::Nothing),

            FeedResult::Composed { string, keysym } => Some(
                string
                    .map(str::to_owned)
                    .or_else(|| keysym.and_then(Keysym::char).map(String::from))
                    .map_or(Composed::Nothing, Composed::Text),
            ),
        }
    }

    fn symbol(&self, code: Keycode, held: ModifierMask) -> Option<Keysym> {
        self.table
            .lookup(self.held.group, held, code)
            .with_ctrl_transform(false)
            .into_iter()
            .next()
            .map(|found| found.keysym())
    }
}

enum Composed {
    Text(String),
    Nothing,
}

impl Masks {
    fn of(keymap: &Keymap) -> Self {
        let named = |name: &str| {
            keymap
                .virtual_modifiers()
                .find(|modifier| modifier.name() == name)
                .map(|modifier| modifier.mask().0)
                .filter(|mask| *mask != 0)
        };

        let alt = named("Alt").unwrap_or(ALT_UNLESS_SAID);
        let logo = named("Super").unwrap_or(SUPER_UNLESS_SAID);

        let of_its_own = |mask: Option<u32>| {
            mask.filter(|mask| mask & (alt | logo | CONTROL | SHIFT) == 0)
                .unwrap_or(0)
        };

        Self {
            alt,
            logo,
            hyper: of_its_own(named("Hyper")),
            meta: of_its_own(named("Meta")),
            num_lock: named("NumLock").unwrap_or(NUM_LOCK_UNLESS_SAID),
        }
    }
}

fn latin_letter(code: u32) -> Option<char> {
    const GRAVE: u32 = 41;

    if code == GRAVE {
        return Some('`');
    }

    ROWS_OF_A_LATIN_LAYOUT.iter().find_map(|(first, letters)| {
        let place = code.checked_sub(*first)?;

        letters.chars().nth(place as usize)
    })
}

fn key_of(symbol: Keysym) -> Option<Key> {
    Some(match symbol {
        syms::Return => Key::Enter,
        syms::Tab | syms::ISO_Left_Tab => Key::Tab,
        syms::BackSpace => Key::Backspace,
        syms::Escape => Key::Escape,
        syms::Insert => Key::Insert,
        syms::Delete => Key::Delete,
        syms::Home => Key::Home,
        syms::End => Key::End,
        syms::Prior => Key::PageUp,
        syms::Next => Key::PageDown,
        syms::Up => Key::Up,
        syms::Down => Key::Down,
        syms::Left => Key::Left,
        syms::Right => Key::Right,
        syms::Menu => Key::Menu,
        syms::Print | syms::Sys_Req => Key::PrintScreen,
        syms::Pause | syms::Break => Key::Pause,
        syms::Caps_Lock => Key::CapsLock,
        syms::Scroll_Lock => Key::ScrollLock,
        syms::Num_Lock => Key::NumLock,
        syms::Shift_L => Key::Held(Held::LeftShift),
        syms::Shift_R => Key::Held(Held::RightShift),
        syms::Control_L => Key::Held(Held::LeftControl),
        syms::Control_R => Key::Held(Held::RightControl),
        syms::Alt_L => Key::Held(Held::LeftAlt),
        syms::Alt_R => Key::Held(Held::RightAlt),
        syms::Super_L => Key::Held(Held::LeftSuper),
        syms::Super_R => Key::Held(Held::RightSuper),
        syms::Hyper_L => Key::Held(Held::LeftHyper),
        syms::Hyper_R => Key::Held(Held::RightHyper),
        syms::Meta_L => Key::Held(Held::LeftMeta),
        syms::Meta_R => Key::Held(Held::RightMeta),
        syms::ISO_Level3_Shift | syms::Mode_switch => Key::Held(Held::LevelThree),
        syms::ISO_Level5_Shift => Key::Held(Held::LevelFive),
        syms::KP_Decimal => Key::Keypad(Keypad::Decimal),
        syms::KP_Divide => Key::Keypad(Keypad::Divide),
        syms::KP_Multiply => Key::Keypad(Keypad::Multiply),
        syms::KP_Subtract => Key::Keypad(Keypad::Subtract),
        syms::KP_Add => Key::Keypad(Keypad::Add),
        syms::KP_Enter => Key::Keypad(Keypad::Enter),
        syms::KP_Equal => Key::Keypad(Keypad::Equal),
        syms::KP_Separator => Key::Keypad(Keypad::Separator),
        syms::KP_Left => Key::Keypad(Keypad::Left),
        syms::KP_Right => Key::Keypad(Keypad::Right),
        syms::KP_Up => Key::Keypad(Keypad::Up),
        syms::KP_Down => Key::Keypad(Keypad::Down),
        syms::KP_Prior => Key::Keypad(Keypad::PageUp),
        syms::KP_Next => Key::Keypad(Keypad::PageDown),
        syms::KP_Home => Key::Keypad(Keypad::Home),
        syms::KP_End => Key::Keypad(Keypad::End),
        syms::KP_Insert => Key::Keypad(Keypad::Insert),
        syms::KP_Delete => Key::Keypad(Keypad::Delete),
        syms::KP_Begin => Key::Keypad(Keypad::Begin),
        syms::XF86AudioPlay => Key::Media(Media::PlayPause),
        syms::XF86AudioPause => Key::Media(Media::Pause),
        syms::XF86AudioStop => Key::Media(Media::Stop),
        syms::XF86AudioForward => Key::Media(Media::FastForward),
        syms::XF86AudioRewind => Key::Media(Media::Rewind),
        syms::XF86AudioNext => Key::Media(Media::Next),
        syms::XF86AudioPrev => Key::Media(Media::Previous),
        syms::XF86AudioRecord => Key::Media(Media::Record),
        syms::XF86AudioLowerVolume => Key::Media(Media::LowerVolume),
        syms::XF86AudioRaiseVolume => Key::Media(Media::RaiseVolume),
        syms::XF86AudioMute => Key::Media(Media::Mute),

        Keysym(raw @ 0xffb0..=0xffb9) => Key::Keypad(Keypad::Digit((raw - 0xffb0) as u8)),
        Keysym(raw @ 0xffbe..=0xffe0) => Key::Function((raw - 0xffbe + 1) as u8),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use kbvm::xkb::{Context, rmlvo::Group};
    use vibeterm_core::{Key, KeyEvent, Keypad, Modifiers, Stroke};

    use super::{
        ALT_UNLESS_SAID, CONTROL, Keyboard, Keys, NUM_LOCK_UNLESS_SAID, SHIFT, SUPER_UNLESS_SAID,
        Silent, Weights,
    };

    const ENTER: u32 = 28;
    const A: u32 = 30;
    const LEFT_SHIFT: u32 = 42;
    const C: u32 = 46;
    const APOSTROPHE: u32 = 40;
    const KEYPAD_FOUR: u32 = 75;

    fn keyboard(layout: &str, variant: &str) -> Option<Keyboard> {
        Keyboard::read(&keymap(layout, variant)?)
    }

    fn keymap(layout: &str, variant: &str) -> Option<Vec<u8>> {
        let context = Context::default();
        let groups = [Group { layout, variant }];

        let keymap = context.keymap_from_names(Silent, None, None, Some(&groups), None);

        keymap.keys().next()?;

        Some(format!("{}", keymap.format()).into_bytes())
    }

    fn held(pressed: u32, latched: u32, locked: u32, group: u32) -> Weights {
        Weights {
            pressed,
            latched,
            locked,
            group,
        }
    }

    fn pressed(keyboard: &mut Keyboard, code: u32) -> Option<KeyEvent> {
        keyboard.stroked(code, Stroke::Press)
    }

    #[test]
    fn what_was_held_while_the_keymap_was_read_holds_for_the_first_key() {
        let Some(keymap) = keymap("us", "") else {
            return;
        };
        let mut keys = Keys::read_by(|read| read());

        keys.begin_to_read(keymap);

        assert_eq!(keys.hold(held(0, 0, NUM_LOCK_UNLESS_SAID, 0)), None);

        let four = keys
            .once_read()
            .unwrap()
            .stroked(KEYPAD_FOUR, Stroke::Press);

        assert_eq!(four.unwrap().text, "4");
        assert_eq!(keys.hold(held(SHIFT, 0, 0, 0)), Some(Modifiers::SHIFT));
    }

    #[test]
    fn a_key_says_what_it_types_and_what_it_is_without_modifiers() {
        let Some(mut keyboard) = keyboard("us", "") else {
            return;
        };

        let plain = pressed(&mut keyboard, A).unwrap();

        keyboard.hold(held(SHIFT, 0, 0, 0));

        let shifted = pressed(&mut keyboard, A).unwrap();

        keyboard.hold(held(CONTROL, 0, 0, 0));

        let held = pressed(&mut keyboard, C).unwrap();

        assert_eq!((plain.key, plain.text.as_str()), (Key::Letter('a'), "a"));
        assert_eq!(
            (shifted.key, shifted.text.as_str()),
            (Key::Letter('a'), "A")
        );
        assert_eq!(shifted.modifiers, Modifiers::SHIFT);
        assert_eq!(held.key, Key::Letter('c'));
        assert_eq!(held.modifiers, Modifiers::CONTROL);
        assert_eq!(pressed(&mut keyboard, ENTER).unwrap().key, Key::Enter);
        assert!(keyboard.repeats(A));
    }

    #[test]
    fn a_layout_that_is_not_latin_says_the_latin_key_too() {
        let Some(mut keyboard) = keyboard("ru", "") else {
            return;
        };
        let event = pressed(&mut keyboard, C).unwrap();

        assert_eq!(event.key, Key::Letter('с'));
        assert_eq!(event.on_a_latin_layout, Some('c'));
    }

    #[test]
    fn the_keypad_types_digits_only_with_num_lock() {
        let Some(mut keyboard) = keyboard("us", "") else {
            return;
        };

        assert_eq!(
            pressed(&mut keyboard, KEYPAD_FOUR).unwrap().key,
            Key::Keypad(Keypad::Left)
        );

        keyboard.hold(held(0, 0, NUM_LOCK_UNLESS_SAID, 0));

        let digit = pressed(&mut keyboard, KEYPAD_FOUR).unwrap();

        assert_eq!(digit.key, Key::Keypad(Keypad::Digit(4)));
        assert_eq!(digit.text, "4");
        assert_eq!(digit.modifiers, Modifiers::NUM_LOCK);
    }

    #[test]
    fn a_dead_key_joins_the_next_letter() {
        let Some(mut keyboard) = keyboard("us", "intl") else {
            return;
        };

        if keyboard.compose.is_none() {
            return;
        }

        assert_eq!(pressed(&mut keyboard, APOSTROPHE), None);

        let composed = pressed(&mut keyboard, A).unwrap();

        assert_eq!(composed.text, "á");
        assert_eq!(composed.modifiers, Modifiers::NONE);
    }

    #[test]
    fn a_chord_skips_compose_and_forgets_a_pending_dead_key() {
        let Some(mut keyboard) = keyboard("us", "intl") else {
            return;
        };

        if keyboard.compose.is_none() {
            return;
        }

        for (mask, expected) in [
            (CONTROL, Modifiers::CONTROL),
            (ALT_UNLESS_SAID, Modifiers::ALT),
            (SUPER_UNLESS_SAID, Modifiers::SUPER),
        ] {
            assert_eq!(pressed(&mut keyboard, APOSTROPHE), None);

            keyboard.hold(held(mask, 0, 0, 0));

            let chord = pressed(&mut keyboard, C).unwrap();

            keyboard.hold(held(0, 0, 0, 0));

            let after = pressed(&mut keyboard, A).unwrap();

            assert_eq!(chord.key, Key::Letter('c'));
            assert_eq!(chord.modifiers, expected);
            assert_eq!(after.text, "a");
        }
    }

    #[test]
    fn a_modifier_key_struck_alone_neither_feeds_nor_forgets_compose() {
        let Some(mut keyboard) = keyboard("us", "intl") else {
            return;
        };

        if keyboard.compose.is_none() {
            return;
        }

        assert_eq!(pressed(&mut keyboard, APOSTROPHE), None);

        let _ = pressed(&mut keyboard, LEFT_SHIFT);

        keyboard.hold(held(SHIFT, 0, 0, 0));

        let composed = pressed(&mut keyboard, A).unwrap();

        assert_eq!(composed.text, "Á");
        assert_eq!(composed.modifiers, Modifiers::NONE);
    }
}
