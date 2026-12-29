use vibeterm_core::{Key, KeyEvent, Stroke};

use crate::{Ink, Rect, Size, Sketch};

const LETTERS: [char; 24] = [
    'a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'l', 'e', 'w', 'r', 'u', 'i', 'o', 'n', 'm', 'c', 'v',
    't', 'y', 'b', 'p', 'x',
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Labels<T> {
    labelled: Vec<(String, T)>,
    typed: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Labelled<T> {
    Chosen(T),
    Left,
    Nothing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Label {
    pub text: String,
    pub typed: usize,
    pub line: u64,
    pub column: u16,
}

impl<T: Clone> Labels<T> {
    pub fn on(things: Vec<T>) -> Self {
        let most = LETTERS.len();
        let long = (1..4)
            .find(|long| things.len() <= most.pow(*long))
            .unwrap_or(4);

        let named = |place: usize| -> String {
            (0..long)
                .rev()
                .map(|step| LETTERS[place / most.pow(step) % most])
                .collect()
        };

        Self {
            labelled: things
                .into_iter()
                .enumerate()
                .map(|(place, thing)| (named(place), thing))
                .collect(),
            typed: String::new(),
        }
    }

    pub fn typed(&mut self, event: &KeyEvent) -> Labelled<T> {
        if event.stroke == Stroke::Release || matches!(event.key, Key::Held(_) | Key::CapsLock) {
            return Labelled::Nothing;
        }

        if event.key == Key::Backspace {
            self.typed.pop();
            return Labelled::Nothing;
        }

        let letter = match event.key {
            Key::Letter(letter) if letter.is_ascii() => Some(letter),
            _ => event.on_a_latin_layout,
        };
        let Some(letter) = letter.map(|letter| letter.to_ascii_lowercase()) else {
            return Labelled::Left;
        };

        self.typed.push(letter);

        let mut left = self
            .labelled
            .iter()
            .filter(|(label, _)| label.starts_with(&self.typed));

        match (left.next(), left.next()) {
            (None, _) => Labelled::Left,
            (Some((label, thing)), None) if *label == self.typed => Labelled::Chosen(thing.clone()),
            _ => Labelled::Nothing,
        }
    }

    pub fn shown(&self, place_of: impl Fn(&T) -> Option<(u64, u16)>) -> Vec<Label> {
        self.labelled
            .iter()
            .filter(|(label, _)| label.starts_with(&self.typed))
            .filter_map(|(label, thing)| {
                let (line, column) = place_of(thing)?;

                Some(Label {
                    text: label.clone(),
                    typed: self.typed.len(),
                    line,
                    column,
                })
            })
            .collect()
    }
}

impl Label {
    pub fn draw(&self, cell: Rect, on: &mut Sketch<'_>) {
        let wear = *on.wear;

        let letters = on.measure.code;
        let aside = on.of(3.0);
        let tall = cell.height.max(letters.height);

        let rect = Rect::new(
            cell.x,
            cell.y,
            self.text.len() as f32 * letters.width + 2.0 * aside,
            tall,
        );
        let (typed, left) = self.text.split_at(self.typed.min(self.text.len()));
        let y = letters.top_within(rect.y, rect.height);

        on.fill(rect, wear.accent, on.of(3.0));

        on.write(
            rect.x + aside + typed.len() as f32 * letters.width,
            y,
            left,
            Ink::of(wear.on_accent, wear.accent)
                .sized(Size::Code)
                .bold(),
        );
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use vibeterm_core::{Key, KeyEvent, Modifiers};

    use super::{LETTERS, Labelled, Labels};

    fn press(letter: char) -> KeyEvent {
        KeyEvent::pressed(Key::Letter(letter), Modifiers::NONE)
    }

    #[test]
    fn every_thing_has_a_label_of_its_own_and_none_begins_another() {
        for count in [1, LETTERS.len(), LETTERS.len() + 1, 700] {
            let labels = Labels::on((0..count).collect());
            let shown: BTreeSet<String> = labels
                .shown(|_| Some((0, 0)))
                .into_iter()
                .map(|label| label.text)
                .collect();
            let long = shown.first().unwrap().len();

            assert_eq!(shown.len(), count);
            assert!(shown.iter().all(|label| label.len() == long));
        }
    }

    #[test]
    fn a_label_typed_chooses_and_anything_else_leaves() {
        let mut labels = Labels::on((0..30).collect::<Vec<usize>>());

        assert_eq!(labels.typed(&press('s')), Labelled::Nothing);
        assert_eq!(labels.shown(|_| Some((0, 0))).len(), 6);
        assert_eq!(labels.typed(&press('d')), Labelled::Chosen(26));

        let mut labels = Labels::on(vec!["one"]);

        assert_eq!(labels.clone().typed(&press('q')), Labelled::Left);
        assert_eq!(
            labels
                .clone()
                .typed(&KeyEvent::pressed(Key::Escape, Modifiers::NONE)),
            Labelled::Left
        );

        let cyrillic = KeyEvent {
            on_a_latin_layout: Some('a'),
            ..press('ф')
        };

        assert_eq!(labels.typed(&cyrillic), Labelled::Chosen("one"));
    }
}
