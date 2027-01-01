use vibeterm_core::KeyEvent;

use crate::{Action, Meeting, Strokes};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does<Text> {
    Act(Action),
    Send(Text),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Fitting {
    strokes: Strokes,
    meeting: Meeting,
    does: Does<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    fitting: Vec<Fitting>,
    struck: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Waits(Waiting),
    Done(Does<String>),
    Dropped,
}

impl Waiting {
    pub fn begun<'a>(
        event: &KeyEvent,
        longer: impl IntoIterator<Item = (Strokes, Does<&'a str>)>,
        met_alone: impl FnOnce() -> Option<Meeting>,
    ) -> Option<Self> {
        let fitting: Vec<Fitting> = longer
            .into_iter()
            .filter_map(|(strokes, does)| {
                let meeting = strokes.first().meets(event)?;
                let does = match does {
                    Does::Act(action) => Does::Act(action),
                    Does::Send(text) => Does::Send(text.to_owned()),
                };

                Some(Fitting {
                    strokes,
                    meeting,
                    does,
                })
            })
            .collect();

        let best = fitting.iter().map(|fitting| fitting.meeting).max()?;

        (Some(best) >= met_alone()).then_some(Self { fitting, struck: 1 })
    }

    pub fn go_on(self, event: &KeyEvent) -> Next {
        let struck = self.struck;
        let fitting: Vec<Fitting> = self
            .fitting
            .into_iter()
            .filter_map(|fitting| {
                let meeting = fitting.strokes.stroke(struck)?.meets(event)?;

                Some(Fitting {
                    meeting: meeting.min(fitting.meeting),
                    ..fitting
                })
            })
            .collect();

        let Some(best) = fitting.iter().map(|fitting| fitting.meeting).max() else {
            return Next::Dropped;
        };
        let struck = struck + 1;
        let met_best = || fitting.iter().filter(|fitting| fitting.meeting == best);

        if met_best().any(|fitting| fitting.strokes.stroke(struck).is_some()) {
            return Next::Waits(Self { fitting, struck });
        }

        met_best()
            .find(|fitting| matches!(fitting.does, Does::Send(_)))
            .or_else(|| met_best().next())
            .map_or(Next::Dropped, |fitting| Next::Done(fitting.does.clone()))
    }

    pub fn struck(&self) -> String {
        let best = self.fitting.iter().map(|fitting| fitting.meeting).max();

        self.fitting
            .iter()
            .find(|fitting| Some(fitting.meeting) == best)
            .map(|fitting| fitting.strokes.written_up_to(self.struck))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::{Key, KeyEvent, Modifiers};

    use super::{Does, Next, Waiting};
    use crate::{Action, Meeting, Strokes};

    fn control(letter: char) -> KeyEvent {
        KeyEvent::pressed(Key::Letter(letter), Modifiers::CONTROL)
    }

    fn plain(letter: char) -> KeyEvent {
        KeyEvent::pressed(Key::Letter(letter), Modifiers::NONE)
    }

    fn begun(event: &KeyEvent, bound: &[(&str, Does<&str>)]) -> Option<Waiting> {
        let bound = bound
            .iter()
            .map(|(text, does)| (text.parse::<Strokes>().unwrap(), *does));

        Waiting::begun(event, bound, || None)
    }

    fn waits(next: Next) -> Waiting {
        match next {
            Next::Waits(waiting) => waiting,
            other => panic!("{other:?}"),
        }
    }

    const BOUND: [(&str, Does<&str>); 3] = [
        ("ctrl+a>c", Does::Act(Action::OpenTab)),
        ("ctrl+a>d>e", Does::Act(Action::CloseTab)),
        ("ctrl+a>ctrl+a", Does::Send("\u{1}")),
    ];

    #[test]
    fn a_stroke_that_completes_a_binding_does_it_and_one_that_goes_on_waits() {
        let waiting = begun(&control('a'), &BOUND).unwrap();

        assert_eq!(waiting.struck(), "ctrl+a");
        assert_eq!(
            waiting.clone().go_on(&plain('c')),
            Next::Done(Does::Act(Action::OpenTab))
        );
        assert_eq!(
            waiting.clone().go_on(&control('a')),
            Next::Done(Does::Send("\u{1}".to_owned()))
        );

        let waiting = waits(waiting.go_on(&plain('d')));

        assert_eq!(waiting.struck(), "ctrl+a>d");
        assert_eq!(
            waiting.go_on(&plain('e')),
            Next::Done(Does::Act(Action::CloseTab))
        );
    }

    #[test]
    fn any_other_key_ends_the_waiting() {
        let escape = KeyEvent::pressed(Key::Escape, Modifiers::NONE);
        let waiting = begun(&control('a'), &BOUND).unwrap();

        assert_eq!(waiting.clone().go_on(&plain('x')), Next::Dropped);
        assert_eq!(waiting.go_on(&escape), Next::Dropped);
        assert_eq!(begun(&control('b'), &BOUND), None);
    }

    #[test]
    fn a_longer_binding_wins_over_a_shorter_one_that_is_its_beginning() {
        let bound = [
            ("ctrl+a>b", Does::Act(Action::OpenTab)),
            ("ctrl+a>b>c", Does::Act(Action::CloseTab)),
        ];
        let waiting = waits(begun(&control('a'), &bound).unwrap().go_on(&plain('b')));

        assert_eq!(
            waiting.go_on(&plain('c')),
            Next::Done(Does::Act(Action::CloseTab))
        );
    }

    #[test]
    fn a_sequence_gives_way_to_a_single_chord_met_better() {
        let sequence = || {
            [(
                "ctrl+plus>c".parse::<Strokes>().unwrap(),
                Does::<&str>::Act(Action::OpenTab),
            )]
        };
        let equals = KeyEvent {
            shifted: Some('+'),
            ..KeyEvent::pressed(Key::Letter('='), Modifiers::CONTROL | Modifiers::SHIFT)
        };

        assert!(Waiting::begun(&equals, sequence(), || Some(Meeting::AsWritten)).is_none());
        assert!(Waiting::begun(&equals, sequence(), || Some(Meeting::ByShiftedSign)).is_some());
    }

    #[test]
    fn the_weakest_stroke_decides_how_well_a_sequence_is_met() {
        let bound = [
            ("ctrl+shift+=>x", Does::Act(Action::OpenTab)),
            ("ctrl+plus>x", Does::Act(Action::CloseTab)),
        ];
        let held = Modifiers::CONTROL | Modifiers::SHIFT;
        let equals = KeyEvent {
            shifted: Some('+'),
            ..KeyEvent::pressed(Key::Letter('='), held)
        };

        let waiting = begun(&equals, &bound).unwrap();

        assert_eq!(
            waiting.go_on(&plain('x')),
            Next::Done(Does::Act(Action::OpenTab))
        );
    }
}
