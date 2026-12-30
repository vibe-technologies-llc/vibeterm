use crate::{Menu, Palette, Question, Search};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Kind {
    Button,
    Switch { is_on: bool },
    Item,
    Entry,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Aloud {
    pub kind: Kind,
    pub within: String,
    pub name: String,
    pub text: String,
    pub about: String,
}

impl Aloud {
    pub(crate) fn of(kind: Kind, within: &str, name: impl Into<String>) -> Self {
        Self {
            kind,
            within: within.to_owned(),
            name: name.into(),
            text: String::new(),
            about: String::new(),
        }
    }

    pub(crate) fn holding(self, text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..self
        }
    }

    pub(crate) fn about(self, about: impl Into<String>) -> Self {
        Self {
            about: about.into(),
            ..self
        }
    }
}

impl<T: Clone> Palette<T> {
    pub fn aloud(&self) -> Aloud {
        const WHAT: &str = "Commands";

        self.picked().map_or_else(
            || Aloud::of(Kind::Item, WHAT, "Nothing found"),
            |entry| {
                let chords = entry.chords.join(" or ");
                let about = [entry.about.as_str(), chords.as_str()];
                let about: Vec<&str> = about.into_iter().filter(|part| !part.is_empty()).collect();

                Aloud::of(Kind::Item, WHAT, entry.text.as_str()).about(about.join(", "))
            },
        )
    }
}

impl<T: Clone> Menu<T> {
    pub fn aloud(&self) -> Aloud {
        const WHAT: &str = "Menu";

        self.picked().map_or_else(
            || Aloud::of(Kind::Item, WHAT, "Nothing chosen"),
            |item| Aloud::of(Kind::Item, WHAT, item.text.as_str()).about(item.chords.join(" or ")),
        )
    }
}

impl<T> Question<T> {
    pub fn aloud(&self) -> Aloud {
        let answer = if self.is_about_to_say_yes() {
            self.yes.as_str()
        } else {
            self.no.as_str()
        };
        let about: Vec<&str> = std::iter::once(self.about.as_str())
            .chain(self.lines.iter().map(String::as_str))
            .filter(|part| !part.is_empty())
            .collect();

        Aloud::of(Kind::Button, &self.asked, answer).about(about.join(" "))
    }
}

impl Search {
    pub fn aloud(&self) -> Aloud {
        let status = if self.field.text.is_empty() {
            String::new()
        } else if self.is_invalid {
            "not a pattern".to_owned()
        } else if self.found == 0 {
            "nothing found".to_owned()
        } else {
            format!("{} of {}", self.shown + 1, self.found)
        };
        let mut parts = Vec::new();

        if !status.is_empty() {
            parts.push(status);
        }

        for (is_on, name) in [
            (self.minds_case, "match case"),
            (self.whole_words, "whole words"),
            (self.is_regex, "regular expression"),
        ] {
            if is_on {
                parts.push(format!("{name} on"));
            }
        }

        Aloud::of(Kind::Entry, "Search", "Search the scrollback")
            .holding(self.field.text.as_str())
            .about(parts.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Key, KeyEvent, Modifiers};

    use super::Kind;
    use crate::{Entry, Icon, Palette, Question};

    #[test]
    fn a_question_tells_what_it_shows_and_its_own_word_for_no() {
        let question = Question::new("Connect?".to_owned(), "To:".to_owned(), "Connect", ())
            .or("Cancel")
            .showing(std::iter::once("evil.org".to_owned()))
            .unless_sure();

        assert_eq!(question.aloud().name, "Cancel");
        assert_eq!(question.aloud().about, "To: evil.org");
    }

    #[test]
    fn a_question_says_which_answer_enter_gives() {
        let mut question = Question::new("Close?".to_owned(), "vim runs".to_owned(), "Close", ());

        assert_eq!(question.aloud().name, "Close");

        question.typed(&KeyEvent::pressed(Key::Tab, Modifiers::NONE));

        let aloud = question.aloud();

        assert_eq!((aloud.kind, aloud.name.as_str()), (Kind::Button, "Keep"));
        assert_eq!(
            (aloud.within.as_str(), aloud.about.as_str()),
            ("Close?", "vim runs")
        );
    }

    #[test]
    fn the_palette_says_what_is_picked_and_its_keys() {
        let entry = |text: &str| Entry {
            means: (),
            icon: Icon::Look,
            text: text.to_owned(),
            about: "a tab".to_owned(),
            chords: vec!["ctrl+t".to_owned()],
            marked: None,
        };
        let mut palette = Palette::of(vec![entry("one"), entry("two")]);

        palette.typed(&KeyEvent::pressed(Key::Down, Modifiers::NONE));

        let aloud = palette.aloud();

        assert_eq!(
            (aloud.name.as_str(), aloud.about.as_str()),
            ("two", "a tab, ctrl+t")
        );

        palette.insert("nothing of the kind");

        assert_eq!(palette.aloud().name, "Nothing found");
    }

    #[test]
    fn search_aloud_tells_of_switches_and_an_invalid_pattern() {
        let mut search = crate::Search {
            minds_case: true,
            whole_words: true,
            is_regex: true,
            is_invalid: true,
            ..crate::Search::default()
        };

        search.field.insert("[");

        let about = search.aloud().about;

        assert!(about.contains("not a pattern"), "{about:?}");
        assert!(about.contains("match case"), "{about:?}");
        assert!(about.contains("whole words"), "{about:?}");
        assert!(about.contains("regular expression"), "{about:?}");
    }
}
