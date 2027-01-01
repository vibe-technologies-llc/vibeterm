use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use vibeterm_core::KeyEvent;

use crate::{Chord, Meeting, Strokes, chord::met_best};

macro_rules! actions {
    ($($action:ident $name:literal $about:literal [$($chord:literal),*]),* $(,)?) => {
        #[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
        pub enum Action {
            $($action),*
        }

        impl Action {
            pub const ALL: &'static [Self] = &[$(Self::$action),*];

            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$action => $name),*
                }
            }

            pub const fn about(self) -> &'static str {
                match self {
                    $(Self::$action => $about),*
                }
            }

            const fn unless_said(self) -> &'static [&'static str] {
                match self {
                    $(Self::$action => &[$($chord),*]),*
                }
            }
        }
    };
}

actions! {
    Copy "copy" "Copy the selection" ["ctrl+shift+c"],
    Paste "paste" "Paste from the clipboard" ["ctrl+shift+v"],
    PasteSelection "paste-selection" "Paste what was last selected" ["shift+insert"],
    SelectAll "select-all" "Select everything" ["ctrl+shift+a"],
    SelectByKeys "select-by-keys" "Select with the keyboard" ["ctrl+shift+space"],
    OpenByLetters "open-by-letters" "Open what is on screen by its letters" ["ctrl+shift+g"],
    CopyByLetters "copy-by-letters" "Copy what is on screen by its letters" ["ctrl+shift+y"],
    TypeByLetters "type-by-letters" "Put what is on screen at the prompt by its letters" [],
    Search "search" "Search the scrollback" ["ctrl+shift+f"],
    SearchTabs "search-tabs" "Search every tab" ["ctrl+alt+shift+f"],
    OpenTab "open-tab" "Open a tab" ["ctrl+shift+t"],
    TabLikeThis "tab-like-this" "Open another tab like this one" [],
    NameTab "name-tab" "Name the tab" [],
    CloseTab "close-tab" "Close the pane, and the tab with its last one" ["ctrl+shift+w"],
    UndoClose "undo-close" "Bring back what was closed" ["ctrl+shift+z"],
    NextTab "next-tab" "Go to the next tab" ["ctrl+tab", "ctrl+page-down"],
    PreviousTab "previous-tab" "Go to the previous tab" ["ctrl+shift+tab", "ctrl+page-up"],
    FormerTab "former-tab" "Go back to the tab one came from" ["ctrl+shift+`"],
    MoveTabRight "move-tab-right" "Move the tab right" ["ctrl+shift+page-down"],
    MoveTabLeft "move-tab-left" "Move the tab left" ["ctrl+shift+page-up"],
    TabOne "tab-1" "Go to the first tab" ["alt+1"],
    TabTwo "tab-2" "Go to the second tab" ["alt+2"],
    TabThree "tab-3" "Go to the third tab" ["alt+3"],
    TabFour "tab-4" "Go to the fourth tab" ["alt+4"],
    TabFive "tab-5" "Go to the fifth tab" ["alt+5"],
    TabSix "tab-6" "Go to the sixth tab" ["alt+6"],
    TabSeven "tab-7" "Go to the seventh tab" ["alt+7"],
    TabEight "tab-8" "Go to the eighth tab" ["alt+8"],
    LastTab "last-tab" "Go to the last tab" ["alt+9"],
    WaitingTab "waiting-tab" "Go to the tab that waits" ["ctrl+shift+j"],
    SplitRight "split-right" "Split to the right" ["ctrl+shift+d"],
    SplitDown "split-down" "Split downwards" ["ctrl+shift+e"],
    PaneLeft "pane-left" "Go to the pane on the left" ["ctrl+alt+left"],
    PaneRight "pane-right" "Go to the pane on the right" ["ctrl+alt+right"],
    PaneUp "pane-up" "Go to the pane above" ["ctrl+alt+up"],
    PaneDown "pane-down" "Go to the pane below" ["ctrl+alt+down"],
    SwapLeft "swap-pane-left" "Change places with the pane on the left" [],
    SwapRight "swap-pane-right" "Change places with the pane on the right" [],
    SwapUp "swap-pane-up" "Change places with the pane above" [],
    SwapDown "swap-pane-down" "Change places with the pane below" [],
    GrowLeft "divider-left" "Move the divider left" ["ctrl+alt+shift+left"],
    GrowRight "divider-right" "Move the divider right" ["ctrl+alt+shift+right"],
    GrowUp "divider-up" "Move the divider up" ["ctrl+alt+shift+up"],
    GrowDown "divider-down" "Move the divider down" ["ctrl+alt+shift+down"],
    EvenOut "even-panes" "Make the panes as large as each other" [],
    FillTheTab "fill-the-tab" "Let the pane fill the tab" ["ctrl+shift+enter"],
    PaneToTab "pane-to-tab" "Give the pane a tab of its own" [],
    TypeInAll "type-in-all" "Type into every pane of the tab" [],
    SaveLayout "save-layout" "Save the tab as a layout" [],
    TabThere "tab-there" "Open a tab on the host this one is on" ["ctrl+shift+s"],
    SplitThere "split-there" "Split onto the host this pane is on" [],
    SftpThere "sftp-there" "Open sftp to the host this one is on" [],
    OpenWindow "open-window" "Open a window" ["ctrl+shift+n"],
    OpenMenu "open-menu" "Open the menu of a right click" ["menu"],
    OpenPalette "open-palette" "Find anything to do" ["ctrl+shift+p"],
    OpenSettings "open-settings" "Open the settings" ["ctrl+,"],
    ScrollUp "scroll-up" "Scroll up a line" ["ctrl+shift+up"],
    ScrollDown "scroll-down" "Scroll down a line" ["ctrl+shift+down"],
    ScrollPageUp "scroll-page-up" "Scroll up a page" ["shift+page-up"],
    ScrollPageDown "scroll-page-down" "Scroll down a page" ["shift+page-down"],
    ScrollToTheTop "scroll-to-the-top" "Scroll to the top" ["shift+home"],
    ScrollToTheBottom "scroll-to-the-bottom" "Scroll to the bottom" ["shift+end"],
    PreviousPrompt "previous-prompt" "Go to the prompt before" ["ctrl+shift+left"],
    NextPrompt "next-prompt" "Go to the prompt after" ["ctrl+shift+right"],
    CopyOutput "copy-output" "Copy the last command's output" ["ctrl+shift+o"],
    SelectOutput "select-output" "Select the last command's output" [],
    EditScrollback "edit-scrollback" "Open the scrollback in the editor" [],
    EditOutput "edit-output" "Open the last command's output in the editor" [],
    ClearScrollback "clear-scrollback" "Forget the scrollback" ["ctrl+shift+k"],
    LargerText "larger-text" "Make the text larger" ["ctrl+plus", "ctrl+="],
    SmallerText "smaller-text" "Make the text smaller" ["ctrl+minus"],
    TextAsSet "text-as-set" "Make the text as large as set" ["ctrl+0"],
    FullScreen "full-screen" "Fill the screen" ["f11"],
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Chords {
    One(Strokes),
    Several(Vec<Strokes>),
}

impl Chords {
    fn as_slice(&self) -> &[Strokes] {
        match self {
            Self::One(chord) => std::slice::from_ref(chord),
            Self::Several(chords) => chords,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Keys(BTreeMap<String, Chords>);

impl Keys {
    pub fn of(&self, action: Action) -> Vec<Strokes> {
        match self.0.get(action.name()) {
            Some(chords) => chords.as_slice().to_vec(),

            None => {
                let begun: Vec<Chord> = self
                    .0
                    .iter()
                    .filter(|(name, _)| is_an_action(name))
                    .flat_map(|(_, chords)| chords.as_slice().iter().map(|strokes| strokes.first()))
                    .collect();

                action
                    .unless_said()
                    .iter()
                    .filter_map(|chord| chord.parse::<Chord>().ok())
                    .filter(|chord| !begun.contains(chord))
                    .map(Strokes::from)
                    .collect()
            }
        }
    }

    pub fn is_said(&self, action: Action) -> bool {
        self.0.contains_key(action.name())
    }

    pub fn bound(&self) -> Bound {
        let mut bound = Bound {
            alone: Vec::new(),
            longer: Vec::new(),
        };

        for action in Action::ALL {
            for strokes in self.of(*action) {
                match strokes.alone() {
                    Some(chord) => bound.alone.push((chord, *action)),
                    None => bound.longer.push((strokes, *action)),
                }
            }
        }

        bound
    }

    pub fn struck_by(&self, event: &KeyEvent) -> Option<Action> {
        self.bound().struck_by(event).map(|(_, action)| action)
    }

    pub(crate) fn unknown(&self) -> impl Iterator<Item = &str> {
        self.0
            .keys()
            .map(String::as_str)
            .filter(|name| !is_an_action(name))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    alone: Vec<(Chord, Action)>,
    longer: Vec<(Strokes, Action)>,
}

impl Bound {
    pub fn struck_by(&self, event: &KeyEvent) -> Option<(Meeting, Action)> {
        met_best(self.alone.iter().copied(), event)
    }

    pub fn longer(&self) -> impl Iterator<Item = (Strokes, Action)> {
        self.longer.iter().copied()
    }
}

fn is_an_action(name: &str) -> bool {
    Action::ALL.iter().any(|action| action.name() == name)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use vibeterm_core::{Key, KeyEvent, Modifiers};

    use super::{Action, Keys};
    use crate::Meeting;

    #[test]
    fn every_action_has_a_name_and_a_chord_of_its_own() {
        let names: BTreeSet<&str> = Action::ALL.iter().map(|action| action.name()).collect();
        let keys = Keys::default();
        let mut chords = BTreeSet::new();

        assert_eq!(names.len(), Action::ALL.len());

        for action in Action::ALL {
            assert_eq!(
                keys.of(*action).len(),
                action.unless_said().len(),
                "{action:?}"
            );

            for chord in keys.of(*action) {
                assert!(chords.insert(chord), "{chord} is struck for two actions");
            }
        }
    }

    #[test]
    fn a_chord_said_for_one_action_is_taken_from_the_other_and_none_unbinds() {
        let keys: Keys =
            toml::from_str("open-tab = \"ctrl+shift+c\"\npaste = []\nsearch = [\"f3\", \"f4\"]\n")
                .unwrap();
        let struck = KeyEvent::pressed(Key::Letter('c'), Modifiers::CONTROL | Modifiers::SHIFT);

        assert_eq!(keys.struck_by(&struck), Some(Action::OpenTab));
        assert!(keys.of(Action::Copy).is_empty());
        assert!(keys.of(Action::Paste).is_empty());
        assert_eq!(keys.of(Action::Search).len(), 2);
    }

    #[test]
    fn an_action_nobody_knows_takes_no_chord_from_the_others() {
        let keys: Keys = toml::from_str("opne-tab = \"ctrl+shift+c\"\n").unwrap();
        let struck = KeyEvent::pressed(Key::Letter('c'), Modifiers::CONTROL | Modifiers::SHIFT);

        assert_eq!(keys.of(Action::Copy), Keys::default().of(Action::Copy));
        assert_eq!(keys.struck_by(&struck), Some(Action::Copy));
        assert_eq!(keys.unknown().collect::<Vec<_>>(), ["opne-tab"]);
    }

    #[test]
    fn a_sequence_said_takes_its_beginning_from_the_default_chords() {
        let keys: Keys = toml::from_str("open-tab = \"ctrl+shift+c>t\"\n").unwrap();
        let struck = KeyEvent::pressed(Key::Letter('c'), Modifiers::CONTROL | Modifiers::SHIFT);

        assert!(keys.of(Action::Copy).is_empty());
        assert_eq!(keys.struck_by(&struck), None);
        assert_eq!(
            keys.bound()
                .longer()
                .map(|(strokes, action)| (strokes.to_string(), action))
                .collect::<Vec<_>>(),
            [("ctrl+shift+c>t".to_owned(), Action::OpenTab)]
        );
        assert_eq!(keys.of(Action::Paste), Keys::default().of(Action::Paste));
    }

    #[test]
    fn a_chord_written_exactly_wins_over_one_met_by_its_shifted_sign() {
        let keys: Keys = toml::from_str("open-tab = \"ctrl+shift+=\"\n").unwrap();
        let held = Modifiers::CONTROL | Modifiers::SHIFT;
        let equals = KeyEvent {
            shifted: Some('+'),
            ..KeyEvent::pressed(Key::Letter('='), held)
        };

        assert_eq!(
            keys.bound().struck_by(&equals),
            Some((Meeting::AsWritten, Action::OpenTab))
        );
        assert_eq!(
            Keys::default().bound().struck_by(&equals),
            Some((Meeting::ByShiftedSign, Action::LargerText))
        );
    }
}
