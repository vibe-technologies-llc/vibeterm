use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;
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

    pub fn deselect(&mut self) {
        self.anchor = None;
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

    fn replace(&mut self, range: Range<usize>, with: &str) {
        let end = range.start + with.len();

        self.text.replace_range(range, with);
        self.anchor = None;
        self.cursor = self
            .text
            .grapheme_indices(true)
            .map(|(place, _)| place)
            .find(|place| *place >= end)
            .unwrap_or(self.text.len());
    }

    pub fn insert(&mut self, text: &str) {
        let shown: String = text.chars().filter(|letter| !letter.is_control()).collect();

        if shown.is_empty() {
            return;
        }

        let taken = self.selected().unwrap_or(self.cursor..self.cursor);

        self.replace(taken, &shown);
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
                let taken = self
                    .selected()
                    .unwrap_or_else(|| self.left_of_the_cursor(by_word)..self.cursor);

                self.replace(taken, "");
            }

            Key::Delete => {
                let taken = self
                    .selected()
                    .unwrap_or_else(|| self.cursor..self.right_of_the_cursor(by_word));

                self.replace(taken, "");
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
        let mut before = self.text[..self.cursor].grapheme_indices(true).rev();

        let start = if by_word {
            before
                .skip_while(|(_, grapheme)| is_a_space(grapheme))
                .take_while(|(_, grapheme)| !is_a_space(grapheme))
                .last()
        } else {
            before.next()
        };

        start.map_or(0, |(place, _)| place)
    }

    fn right_of_the_cursor(&self, by_word: bool) -> usize {
        let after = &self.text[self.cursor..];
        let mut graphemes = after.grapheme_indices(true);

        let length = if by_word {
            graphemes.find(|(_, grapheme)| !is_a_space(grapheme));
            graphemes
                .find(|(_, grapheme)| is_a_space(grapheme))
                .map_or(after.len(), |(place, _)| place)
        } else {
            graphemes.next().map_or(0, |(_, grapheme)| grapheme.len())
        };

        self.cursor + length
    }
}

fn is_a_space(grapheme: &str) -> bool {
    grapheme.starts_with(char::is_whitespace)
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

    const GRAPHEMES: [(&str, &str); 5] = [
        ("an accent apart", "e\u{301}"),
        ("a family", "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}"),
        ("a flag", "\u{1f1e9}\u{1f1ea}"),
        ("a Hangul syllable in jamo", "\u{1100}\u{1161}\u{11a8}"),
        ("a plain letter", "q"),
    ];

    #[test]
    fn the_caret_goes_over_each_grapheme_whole() {
        for (name, one) in GRAPHEMES {
            let text = [one, one].concat();
            let mut field = TextField::with(&text);

            press(&mut field, Key::Left, Modifiers::NONE);

            assert_eq!(field.before_the_cursor(), one, "{name}");

            press(&mut field, Key::Left, Modifiers::NONE);

            assert_eq!(field.before_the_cursor(), "", "{name}");

            press(&mut field, Key::Right, Modifiers::NONE);

            assert_eq!(field.before_the_cursor(), one, "{name}");

            press(&mut field, Key::End, Modifiers::NONE);

            assert_eq!(field.before_the_cursor(), text, "{name}");

            press(&mut field, Key::Home, Modifiers::NONE);

            assert_eq!(field.before_the_cursor(), "", "{name}");
        }
    }

    #[test]
    fn backspace_and_delete_take_one_grapheme_whole() {
        for (name, one) in GRAPHEMES {
            let mut field = TextField::with(&["a", one, one, "b"].concat());

            press(&mut field, Key::Left, Modifiers::NONE);
            press(&mut field, Key::Backspace, Modifiers::NONE);

            assert_eq!(field.text, ["a", one, "b"].concat(), "{name}");

            press(&mut field, Key::Home, Modifiers::NONE);
            press(&mut field, Key::Right, Modifiers::NONE);
            press(&mut field, Key::Delete, Modifiers::NONE);

            assert_eq!(field.text, "ab", "{name}");
            assert_eq!(field.before_the_cursor(), "a", "{name}");
        }
    }

    #[test]
    fn shift_selects_each_grapheme_whole() {
        for (name, one) in GRAPHEMES {
            let mut field = TextField::with(&[one, one].concat());

            press(&mut field, Key::Left, Modifiers::SHIFT);

            assert_eq!(field.selected_text(), Some(one), "{name}");

            press(&mut field, Key::Home, Modifiers::NONE);
            press(&mut field, Key::Right, Modifiers::SHIFT);

            assert_eq!(field.selected_text(), Some(one), "{name}");

            field.insert("z");

            assert_eq!(field.text, ["z", one].concat(), "{name}");
        }
    }

    #[test]
    fn a_word_is_gone_over_and_deleted_by_whole_graphemes() {
        for (name, one) in GRAPHEMES {
            let word = [one, one].concat();
            let marked = " \u{301}";

            let text = [&word, marked, &word].concat();
            let mut field = TextField::with(&text);

            press(&mut field, Key::Left, Modifiers::CONTROL);

            assert_eq!(
                field.before_the_cursor(),
                [&word, marked].concat(),
                "{name}"
            );

            press(&mut field, Key::Home, Modifiers::NONE);
            press(&mut field, Key::Right, Modifiers::CONTROL);

            assert_eq!(field.before_the_cursor(), word, "{name}");

            press(&mut field, Key::Delete, Modifiers::CONTROL);

            assert_eq!(field.text, word, "{name}");

            press(&mut field, Key::Backspace, Modifiers::CONTROL);

            assert_eq!(field.text, "", "{name}");
        }
    }

    #[test]
    fn an_edit_that_joins_what_is_around_it_leaves_the_caret_after_the_whole() {
        let mut flag = TextField::with("\u{1f1e9}x\u{1f1ea}");

        press(&mut flag, Key::Left, Modifiers::NONE);
        press(&mut flag, Key::Backspace, Modifiers::NONE);

        assert_eq!(flag.before_the_cursor(), "\u{1f1e9}\u{1f1ea}");

        let mut accent = TextField::with("\u{301}");

        press(&mut accent, Key::Home, Modifiers::NONE);
        accent.insert("e");

        assert_eq!(accent.before_the_cursor(), "e\u{301}");

        let mut picked = TextField::with("\u{1f1e9}x\u{1f1ea}");

        press(&mut picked, Key::Left, Modifiers::NONE);
        press(&mut picked, Key::Left, Modifiers::SHIFT);
        press(&mut picked, Key::Delete, Modifiers::NONE);

        assert_eq!(picked.before_the_cursor(), "\u{1f1e9}\u{1f1ea}");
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
