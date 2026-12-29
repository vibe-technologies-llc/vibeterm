use vibeterm_config::Action;
use vibeterm_core::{Key, Modifiers, Rgb};

use super::{
    Told,
    fields::{Control, Field},
};
use crate::{Ink, Measure, Rect, Size, Sketch, mixed};

pub const HELD_SHOWN: f32 = 36.0;
pub const KEYS_TALL: f32 = 252.0;

const ROWS: f32 = 6.0;
const GAP: f32 = 5.0;

type Cap = (&'static str, &'static str, f32);

const CAPS: [&[Cap]; 6] = [
    &[
        ("escape", "esc", 1.0),
        ("f1", "f1", 1.0),
        ("f2", "f2", 1.0),
        ("f3", "f3", 1.0),
        ("f4", "f4", 1.0),
        ("f5", "f5", 1.0),
        ("f6", "f6", 1.0),
        ("f7", "f7", 1.0),
        ("f8", "f8", 1.0),
        ("f9", "f9", 1.0),
        ("f10", "f10", 1.0),
        ("f11", "f11", 1.0),
        ("f12", "f12", 1.0),
        ("insert", "ins", 1.0),
        ("delete", "del", 1.0),
    ],
    &[
        ("`", "`", 1.0),
        ("1", "1", 1.0),
        ("2", "2", 1.0),
        ("3", "3", 1.0),
        ("4", "4", 1.0),
        ("5", "5", 1.0),
        ("6", "6", 1.0),
        ("7", "7", 1.0),
        ("8", "8", 1.0),
        ("9", "9", 1.0),
        ("0", "0", 1.0),
        ("minus", "-", 1.0),
        ("=", "=", 1.0),
        ("backspace", "back", 1.6),
        ("home", "home", 1.0),
    ],
    &[
        ("tab", "tab", 1.4),
        ("q", "q", 1.0),
        ("w", "w", 1.0),
        ("e", "e", 1.0),
        ("r", "r", 1.0),
        ("t", "t", 1.0),
        ("y", "y", 1.0),
        ("u", "u", 1.0),
        ("i", "i", 1.0),
        ("o", "o", 1.0),
        ("p", "p", 1.0),
        ("[", "[", 1.0),
        ("]", "]", 1.0),
        ("\\", "\\", 1.2),
        ("page-up", "pgup", 1.0),
    ],
    &[
        ("", "caps", 1.7),
        ("a", "a", 1.0),
        ("s", "s", 1.0),
        ("d", "d", 1.0),
        ("f", "f", 1.0),
        ("g", "g", 1.0),
        ("h", "h", 1.0),
        ("j", "j", 1.0),
        ("k", "k", 1.0),
        ("l", "l", 1.0),
        (";", ";", 1.0),
        ("'", "'", 1.0),
        ("enter", "enter", 1.95),
        ("page-down", "pgdn", 1.0),
    ],
    &[
        ("shift", "shift", 2.2),
        ("z", "z", 1.0),
        ("x", "x", 1.0),
        ("c", "c", 1.0),
        ("v", "v", 1.0),
        ("b", "b", 1.0),
        ("n", "n", 1.0),
        ("m", "m", 1.0),
        (",", ",", 1.0),
        (".", ".", 1.0),
        ("/", "/", 1.0),
        ("shift", "shift", 1.5),
        ("up", "↑", 1.0),
        ("end", "end", 1.0),
    ],
    &[
        ("ctrl", "ctrl", 1.4),
        ("super", "super", 1.2),
        ("alt", "alt", 1.3),
        ("space", "", 6.2),
        ("alt", "alt", 1.2),
        ("ctrl", "ctrl", 1.3),
        ("left", "←", 1.0),
        ("down", "↓", 1.0),
        ("right", "→", 1.0),
    ],
];
const HELD: [(&str, Modifiers); 4] = [
    ("ctrl", Modifiers::CONTROL),
    ("alt", Modifiers::ALT),
    ("shift", Modifiers::SHIFT),
    ("super", Modifiers::SUPER),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keyboard {
    pub at: Rect,
    pub chips: f32,
}

pub struct Chip {
    pub held: Modifiers,
    pub name: String,
    pub count: usize,
    pub rect: Rect,
}

struct Placed {
    name: &'static str,
    shown: &'static str,
    rect: Rect,
}

pub fn unless_chosen() -> Modifiers {
    Modifiers::CONTROL | Modifiers::SHIFT
}

pub fn is_struck_with(field: &Field, held: Modifiers) -> bool {
    matches!(&field.control, Control::Chords(chords) if chords.iter().any(|chord| chord.held == held))
}

fn name_of(held: Modifiers) -> String {
    let names: Vec<&str> = HELD
        .iter()
        .filter(|(_, modifier)| held.has(*modifier))
        .map(|(name, _)| *name)
        .collect();

    if names.is_empty() {
        "alone".to_owned()
    } else {
        names.join(" ")
    }
}

impl Keyboard {
    pub fn chips(&self, told: &Told<'_>, measure: &Measure) -> Vec<Chip> {
        let mut counts: Vec<(Modifiers, usize)> = Vec::new();

        for action in Action::ALL {
            for chord in told.config.keys.of(*action) {
                match counts.iter_mut().find(|(held, _)| *held == chord.held) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((chord.held, 1)),
                }
            }
        }

        counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));

        let mut left = self.at.x;

        counts
            .into_iter()
            .map(|(held, count)| {
                let name = name_of(held);
                let width = measure.width_of(&name)
                    + measure.width_in(Size::Small, &count.to_string())
                    + measure.of(29.0);
                let rect = Rect::new(left, self.at.y, width, measure.of(26.0));

                left += width + measure.of(4.0);

                Chip {
                    held,
                    name,
                    count,
                    rect,
                }
            })
            .take_while(|chip| chip.rect.right() <= self.at.right())
            .collect()
    }

    pub fn modifier_at(&self, x: f32, y: f32, measure: &Measure) -> Option<Modifiers> {
        let placed = self
            .placed(measure)
            .into_iter()
            .find(|placed| placed.rect.holds(x, y))?;

        HELD.iter()
            .find(|(name, _)| *name == placed.name)
            .map(|(_, modifier)| *modifier)
    }

    fn placed(&self, measure: &Measure) -> Vec<Placed> {
        let gap = measure.of(GAP);
        let top = self.at.y + self.chips;

        let tall = ((self.at.bottom() - top + gap) / ROWS - gap).floor();

        (0..)
            .zip(CAPS)
            .flat_map(|(row, caps)| {
                let units: f32 = caps.iter().map(|(.., units)| units).sum();
                let unit = (self.at.width - gap * (caps.len() - 1) as f32) / units;
                let y = top + (tall + gap) * row as f32;
                let mut left = self.at.x;

                caps.iter()
                    .map(|(name, shown, units)| {
                        let right = left + unit * units;
                        let rect = Rect::new(left.round(), y, right.round() - left.round(), tall);

                        left = right + gap;
                        Placed { name, shown, rect }
                    })
                    .collect::<Vec<Placed>>()
            })
            .collect()
    }

    pub fn draw(
        &self,
        held: Modifiers,
        pointed_at: &[Key],
        told: &Told<'_>,
        inset: Rgb,
        on: &mut Sketch<'_>,
    ) {
        let wear = *on.wear;
        let radius = on.of(7.0);

        for chip in self.chips(told, on.measure) {
            let is_chosen = chip.held == held;
            let (behind, colour) = if is_chosen {
                (wear.accent, wear.on_accent)
            } else {
                (inset, wear.faint)
            };
            let inner = Rect {
                x: chip.rect.x + on.of(11.0),
                width: chip.rect.width - on.of(22.0),
                ..chip.rect
            };

            let ink = Ink::of(colour, behind);

            on.fill(chip.rect, behind, chip.rect.height / 2.0);
            on.left(inner, &chip.name, ink);
            on.right(inner, &chip.count.to_string(), ink.small());
        }

        let struck: Vec<String> = Action::ALL
            .iter()
            .flat_map(|action| told.config.keys.of(*action))
            .filter(|chord| chord.held == held)
            .map(|chord| {
                let name = vibeterm_config::Chord::new(Modifiers::NONE, chord.key).to_string();

                if name == "plus" { "=".to_owned() } else { name }
            })
            .collect();
        let pointed_at: Vec<String> = pointed_at
            .iter()
            .map(|key| vibeterm_config::Chord::new(Modifiers::NONE, *key).to_string())
            .collect();

        for Placed { name, shown, rect } in self.placed(on.measure) {
            let is_held = HELD
                .iter()
                .any(|(modifier, bit)| *modifier == name && held.has(*bit));
            let is_struck = struck.iter().any(|key| key == name);

            let (behind, colour) = if is_held {
                (wear.accent, wear.on_accent)
            } else if is_struck {
                (mixed(wear.ground, wear.accent, 0.26), wear.text)
            } else {
                (inset, wear.faint)
            };

            on.fill(rect, behind, radius);

            if is_struck {
                on.border(rect, wear.accent, radius, on.thin());
            }

            if pointed_at.iter().any(|key| key == name) {
                on.border(rect, wear.text, radius, on.of(2.0).max(1.0));
            }

            on.middle(rect, shown, Ink::of(colour, behind).small());
        }
    }
}
