use std::ops::Range;

use vibeterm_core::{Key, KeyEvent, Modifiers, Stroke};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TextField {
    pub text: String,
    cursor: usize,
    anchor: Option<usize>,
}

impl TextField {
    pub fn with(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            cursor: text.len(),
            anchor: None,
        }
    }

    pub fn before_the_cursor(&self) -> &str {
        &self.text[..self.cursor]
    }

    pub fn select_all(&mut self) {
        self.cursor = self.text.len();
        self.anchor = (!self.text.is_empty()).then_some(0);
    }

    pub fn selected(&self) -> Option<Range<usize>> {
        let anchor = self.anchor?;

        (anchor != self.cursor).then(|| anchor.min(self.cursor)..anchor.max(self.cursor))
    }

    pub fn selected_text(&self) -> Option<&str> {
        self.selected().map(|range| &self.text[range])
    }

    pub fn is_selected_in_by(&self, event: &KeyEvent) -> bool {
        let held = event.modifiers.without_locks();

        !self.text.is_empty()
            && held.has(Modifiers::SHIFT)
            && (held & !(Modifiers::SHIFT | Modifiers::CONTROL)).is_empty()
            && matches!(event.key, Key::Left | Key::Right | Key::Home | Key::End)
    }

    pub fn is_changed_by(&mut self, event: &KeyEvent) -> bool {
        let before = self.text.clone();

        self.typed(event);
        self.text != before
    }

    fn move_to(&mut self, place: usize, selects: bool) {
        self.anchor = selects.then(|| self.anchor.unwrap_or(self.cursor));
        self.cursor = place;
    }

    fn delete_selected(&mut self) -> bool {
        let Some(range) = self.selected() else {
            self.anchor = None;
            return false;
        };

        self.text.replace_range(range.clone(), "");
        self.cursor = range.start;
        self.anchor = None;
        true
    }

    pub fn insert(&mut self, text: &str) {
        let shown: String = text.chars().filter(|letter| !letter.is_control()).collect();

        if shown.is_empty() {
            return;
        }

        self.delete_selected();
        self.text.insert_str(self.cursor, &shown);
        self.cursor += shown.len();
    }

    pub fn typed(&mut self, event: &KeyEvent) -> bool {
        if event.stroke == Stroke::Release {
            return false;
        }

        let held = event.modifiers.without_locks();
        let selects = held.has(Modifiers::SHIFT);
        let by_word = held & !Modifiers::SHIFT == Modifiers::CONTROL;

        match event.key {
            Key::Letter('a') if held == Modifiers::CONTROL => self.select_all(),

            Key::Backspace => {
                if !self.delete_selected() {
                    let start = self.left_of_the_cursor(by_word);

                    self.text.replace_range(start..self.cursor, "");
                    self.cursor = start;
                }
            }

            Key::Delete => {
                if !self.delete_selected() {
                    let end = self.right_of_the_cursor(by_word);

                    self.text.replace_range(self.cursor..end, "");
                }
            }

            Key::Left => {
                let place = match self.selected() {
                    Some(range) if !by_word && !selects => range.start,
                    _ => self.left_of_the_cursor(by_word),
                };

                self.move_to(place, selects);
            }

            Key::Right => {
                let place = match self.selected() {
                    Some(range) if !by_word && !selects => range.end,
                    _ => self.right_of_the_cursor(by_word),
                };

                self.move_to(place, selects);
            }

            Key::Home => self.move_to(0, selects),
            Key::End => self.move_to(self.text.len(), selects),

            _ if (held & !Modifiers::SHIFT).is_empty() && !event.text.is_empty() => {
                self.insert(&event.text);
            }

            _ => return false,
        }

        true
    }

    fn left_of_the_cursor(&self, by_word: bool) -> usize {
        let before = &self.text[..self.cursor];

        if by_word {
            return before
                .trim_end()
                .char_indices()
                .rfind(|(_, letter)| letter.is_whitespace())
                .map_or(0, |(place, space)| place + space.len_utf8());
        }

        before
            .char_indices()
            .next_back()
            .map_or(0, |(place, _)| place)
    }

    fn right_of_the_cursor(&self, by_word: bool) -> usize {
        let after = &self.text[self.cursor..];

        if by_word {
            let word = after.trim_start();
            let skipped = after.len() - word.len();

            return self.cursor + skipped + word.find(char::is_whitespace).unwrap_or(word.len());
        }

        after
            .chars()
            .next()
            .map_or(self.cursor, |letter| self.cursor + letter.len_utf8())
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Key, KeyEvent, Modifiers};

    use super::TextField;

    fn press(field: &mut TextField, key: Key, held: Modifiers) {
        assert!(field.typed(&KeyEvent::pressed(key, held)));
    }

    #[test]
    fn a_field_is_edited_by_letter_and_by_word() {
        let mut field = TextField::with("one twö three");

        press(&mut field, Key::Backspace, Modifiers::CONTROL);

        assert_eq!(field.text, "one twö ");

        press(&mut field, Key::Left, Modifiers::NONE);
        press(&mut field, Key::Backspace, Modifiers::NONE);

        assert_eq!(field.text, "one tw ");

        press(&mut field, Key::Home, Modifiers::NONE);
        press(&mut field, Key::Right, Modifiers::CONTROL);
        press(&mut field, Key::Delete, Modifiers::NONE);

        assert_eq!(field.text, "onetw ");
        assert_eq!(field.before_the_cursor(), "one");

        field.insert("a\nb\x1b");

        assert_eq!(field.text, "oneabtw ");
    }

    #[test]
    fn shift_selects_by_letter_by_word_and_to_the_ends() {
        let mut field = TextField::with("one two three");
        let both = Modifiers::SHIFT | Modifiers::CONTROL;

        press(&mut field, Key::Left, Modifiers::SHIFT);
        press(&mut field, Key::Left, Modifiers::SHIFT);

        assert_eq!(field.selected_text(), Some("ee"));

        press(&mut field, Key::Right, Modifiers::SHIFT);

        assert_eq!(field.selected_text(), Some("e"));

        press(&mut field, Key::Left, both);
        press(&mut field, Key::Left, both);

        assert_eq!(field.selected_text(), Some("two three"));

        press(&mut field, Key::Home, Modifiers::SHIFT);

        assert_eq!(field.selected_text(), Some("one two three"));

        press(&mut field, Key::Right, Modifiers::NONE);

        assert_eq!(field.selected_text(), None);
        assert_eq!(field.before_the_cursor(), "one two three");

        press(&mut field, Key::Left, both);
        press(&mut field, Key::Backspace, Modifiers::NONE);

        assert_eq!(field.text, "one two ");
    }

    #[test]
    fn a_space_of_any_length_parts_two_words() {
        let mut field = TextField::with("a\u{3000}b");

        press(&mut field, Key::Left, Modifiers::CONTROL);

        assert_eq!(field.before_the_cursor(), "a\u{3000}");

        press(&mut field, Key::Backspace, Modifiers::CONTROL);

        assert_eq!(field.text, "b");
    }

    #[test]
    fn a_key_with_a_modifier_is_left_to_others() {
        let mut field = TextField::default();
        let event = KeyEvent {
            text: "c".to_owned(),
            ..KeyEvent::pressed(Key::Letter('c'), Modifiers::CONTROL)
        };

        assert!(!field.typed(&event));
        assert_eq!(field.text, "");
    }

    #[test]
    fn selecting_all_replaces_or_clears_the_whole_field() {
        let mut field = TextField::with("initial");

        field.select_all();

        assert_eq!(field.selected(), Some(0..7));

        field.insert("new");

        assert_eq!(field.text, "new");
        assert_eq!(field.selected(), None);

        press(&mut field, Key::Letter('a'), Modifiers::CONTROL);

        assert_eq!(field.selected(), Some(0..3));

        press(&mut field, Key::Backspace, Modifiers::NONE);

        assert_eq!(field.text, "");
        assert_eq!(field.selected(), None);
    }
}
