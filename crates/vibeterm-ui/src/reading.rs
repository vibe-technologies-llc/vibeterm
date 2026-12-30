use vibeterm_core::Rgb;

use crate::{
    Coming, Entrance, Icon, Ink, Measure, PaneId, Rect, Size, Sketch, State,
    chrome::draw_state,
    mixed,
    wear::{LETTER, TINTED, legible},
};

const PILL: f32 = 30.0;
const FROM_THE_EDGE: f32 = 14.0;
const INSET: f32 = 4.0;
const AFTER_THE_SIGN: f32 = 8.0;
const ASIDE: f32 = 13.0;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum ReadingPart {
    Command,
    NewLines,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub pane: PaneId,
    pub within: Rect,
    pub under: Option<Rect>,
    pub shows_the_command: bool,
    pub counts_new_lines: bool,
    pub at_work: Option<State>,
    pub pointed: Option<ReadingPart>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutOfSight<'a> {
    pub command: Option<&'a str>,
    pub took: &'a str,
    pub failed_with: Option<i32>,
    pub new_lines: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct CommandLaid {
    pill: Rect,
    command: Rect,
    took: Option<Rect>,
    failure: Option<(Rect, String)>,
}

impl Reading {
    fn command(&self, out: &OutOfSight<'_>, measure: &Measure) -> Option<CommandLaid> {
        const WIDEST: f32 = 460.0;
        const LEAST_OF_A_COMMAND: f32 = 96.0;
        const BETWEEN: f32 = 12.0;

        let command = out.command.filter(|_| self.shows_the_command)?;

        let margin = measure.of(FROM_THE_EDGE);
        let inset = measure.of(INSET);
        let between = measure.of(BETWEEN);
        let height = height_of_a_pill(measure);

        let sign = height + measure.of(AFTER_THE_SIGN) - inset;

        let widest = measure
            .of(WIDEST)
            .min(self.within.width - 2.0 * margin)
            .floor();

        let failure = out.failed_with.map(|code| format!("exit {code}"));
        let width_of_the_failure = failure.as_deref().map_or(0.0, |failure| {
            measure.width_in(Size::Small, failure) + 2.0 * measure.of(9.0)
        });
        let width_of_the_time = if out.took.is_empty() {
            0.0
        } else {
            measure.width_in(Size::Small, out.took)
        };

        let end = if failure.is_some() {
            between + width_of_the_failure + inset
        } else {
            measure.of(ASIDE)
        };
        let time = if width_of_the_time > 0.0 {
            between + width_of_the_time
        } else {
            0.0
        };

        let has_room_beside =
            |beside: f32| widest - sign - beside >= measure.of(LEAST_OF_A_COMMAND);
        let shows_the_time = time > 0.0 && has_room_beside(time + end);
        let shows_the_failure = failure.is_some() && has_room_beside(end);

        let end = if shows_the_failure || failure.is_none() {
            end
        } else {
            measure.of(ASIDE)
        };
        let beside = end + if shows_the_time { time } else { 0.0 };

        let said = measure.width_in(Size::Code, command).ceil();
        let width = (sign + said + beside).min(widest);

        let pill = self.in_the_corner(width, [self.under, None], measure);

        let leaves_room_below = pill.bottom() + 2.0 * margin + height <= self.within.bottom();

        if width <= sign + beside || !leaves_room_below {
            return None;
        }

        let chip = Rect {
            x: pill.right() - inset - width_of_the_failure,
            width: width_of_the_failure,
            ..pill.inset(inset)
        };
        let command = Rect {
            x: pill.x + sign,
            width: width - sign - beside,
            ..pill
        };

        Some(CommandLaid {
            pill,
            command,
            took: shows_the_time.then_some(Rect {
                x: command.right() + between,
                width: width_of_the_time,
                ..pill
            }),
            failure: failure
                .filter(|_| shows_the_failure)
                .map(|failure| (chip, failure)),
        })
    }

    fn work(&self, out: &OutOfSight<'_>, measure: &Measure) -> Option<(Rect, State)> {
        let state = self.at_work?;
        let command = self.command(out, measure).map(|laid| laid.pill);

        let sign = height_of_a_pill(measure);
        let width = (sign + measure.width_of(told(state)) + measure.of(ASIDE)).ceil();
        let pill = self.in_the_corner(width, [self.under, command], measure);

        let has_room = pill.x >= self.within.x && pill.bottom() <= self.within.bottom();

        has_room.then_some((pill, state))
    }

    fn in_the_corner(&self, width: f32, under: [Option<Rect>; 2], measure: &Measure) -> Rect {
        let margin = measure.of(FROM_THE_EDGE);
        let corner = Rect::new(
            self.within.right() - margin - width,
            self.within.y + margin,
            width,
            height_of_a_pill(measure),
        );

        under.into_iter().flatten().fold(corner, |pill, under| {
            let is_in_the_way = under.x < pill.right()
                && pill.x < under.right()
                && under.y < pill.bottom()
                && pill.y < under.bottom() + measure.of(INSET);

            if is_in_the_way {
                Rect {
                    y: under.bottom() + measure.of(8.0),
                    ..pill
                }
            } else {
                pill
            }
        })
    }

    fn new_lines(&self, out: &OutOfSight<'_>, measure: &Measure) -> Option<Rect> {
        if !self.counts_new_lines || out.new_lines == 0 {
            return None;
        }

        let height = height_of_a_pill(measure);
        let beside = height - measure.of(INSET) + measure.of(AFTER_THE_SIGN) + measure.of(ASIDE);
        let width = (measure.width_of(&said(out.new_lines)) + beside).ceil();

        Some(Rect::new(
            (self.within.x + (self.within.width - width) / 2.0).round(),
            self.within.bottom() - measure.of(FROM_THE_EDGE) - height,
            width,
            height,
        ))
    }

    pub fn part_at(
        &self,
        (x, y): (f32, f32),
        out: &OutOfSight<'_>,
        measure: &Measure,
    ) -> Option<ReadingPart> {
        let holds = |rect: Option<Rect>| rect.is_some_and(|rect| rect.holds(x, y));

        if holds(self.new_lines(out, measure)) {
            Some(ReadingPart::NewLines)
        } else if holds(self.command(out, measure).map(|laid| laid.pill)) {
            Some(ReadingPart::Command)
        } else {
            None
        }
    }

    pub fn draw(&self, out: &OutOfSight<'_>, on: &mut Sketch<'_>) {
        if let Some((laid, command)) = self.command(out, on.measure).zip(out.command) {
            self.draw_the_command(&laid, command, out.took, on);
        }

        if let Some((pill, state)) = self.work(out, on.measure) {
            self.draw_the_work(pill, state, on);
        }

        if let Some(rect) = self.new_lines(out, on.measure) {
            self.draw_the_new_lines(rect, out.new_lines, on);
        }
    }

    fn draw_the_command(&self, laid: &CommandLaid, command: &str, took: &str, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let lowered = laid.pill.y - self.within.y;

        on.come(Coming::from(Entrance::Command(self.pane), (0.0, -on.of(10.0))).at((0.0, lowered)));

        let behind = self.draw_a_pill(laid.pill, ReadingPart::Command, Icon::Up, on);

        on.left(
            laid.command,
            command,
            Ink::of(wear.text, behind).sized(Size::Code),
        );

        if let Some(rect) = laid.took {
            on.left(rect, took, Ink::of(wear.faint, behind).small());
        }

        if let Some((chip, failure)) = &laid.failure {
            let ground = mixed(behind, wear.danger, TINTED);

            on.fill(*chip, ground, chip.height / 2.0);
            on.middle(
                *chip,
                failure,
                Ink::of(legible(wear.danger, ground, LETTER), ground).small(),
            );
        }

        on.entered();
    }

    fn draw_the_work(&self, pill: Rect, state: State, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let behind = wear.raised;
        let lowered = pill.y - self.within.y;

        let sign = Rect {
            width: pill.height - 2.0 * on.of(INSET),
            ..pill.inset(on.of(INSET))
        };
        let colour = match state {
            State::Waiting => legible(wear.warning, behind, LETTER),
            State::Failed => legible(wear.danger, behind, LETTER),
            _ => wear.text,
        };

        on.come(Coming::from(Entrance::Work(self.pane), (0.0, -on.of(10.0))).at((0.0, lowered)));
        on.card(pill, behind, pill.height / 2.0);
        draw_state(state, sign, behind, on);
        on.left(
            Rect {
                x: sign.right() + on.of(INSET),
                width: pill.right() - sign.right() - on.of(INSET),
                ..pill
            },
            told(state),
            Ink::of(colour, behind),
        );
        on.entered();
    }

    fn draw_the_new_lines(&self, rect: Rect, new_lines: usize, on: &mut Sketch<'_>) {
        let wear = *on.wear;

        on.enter(Entrance::NewLines(self.pane), (0.0, 10.0));

        let behind = self.draw_a_pill(rect, ReadingPart::NewLines, Icon::Down, on);
        let left = rect.x + rect.height - on.of(INSET) + on.of(AFTER_THE_SIGN);

        on.left(
            Rect {
                x: left,
                width: (rect.right() - left).max(0.0),
                ..rect
            },
            &said(new_lines),
            Ink::of(wear.text, behind),
        );
        on.entered();
    }

    fn draw_a_pill(&self, rect: Rect, part: ReadingPart, icon: Icon, on: &mut Sketch<'_>) -> Rgb {
        let wear = *on.wear;
        let is_pointed = self.pointed == Some(part);

        let within = rect.inset(on.thin());
        let sign = Rect {
            width: rect.height - 2.0 * on.of(INSET),
            ..rect.inset(on.of(INSET))
        };

        let (behind, ground, ink) = if is_pointed {
            (wear.lifted, wear.accent, wear.on_accent)
        } else {
            (wear.raised, wear.lifted, wear.text)
        };

        on.card(rect, wear.raised, rect.height / 2.0);
        on.glow(
            (part, self.pane),
            within,
            wear.lifted,
            within.height / 2.0,
            is_pointed,
        );
        on.fill(sign, wear.lifted, sign.height / 2.0);
        on.glow(
            (part, self.pane, "sign"),
            sign,
            wear.accent,
            sign.height / 2.0,
            is_pointed,
        );
        on.icon_within(sign, 12.0, icon, ink, ground);

        behind
    }
}

fn height_of_a_pill(measure: &Measure) -> f32 {
    measure.of(PILL).max(measure.plain.height)
}

const fn told(state: State) -> &'static str {
    match state {
        State::Waiting => "Waiting for you",
        State::Failed => "Failed",
        _ => "Working",
    }
}

fn said(new_lines: usize) -> String {
    match new_lines {
        1 => "1 new line".to_owned(),
        2..=9999 => format!("{new_lines} new lines"),
        _ => format!("{} 000 new lines", new_lines / 1000),
    }
}

#[cfg(test)]
mod tests {
    use super::{OutOfSight, Reading, ReadingPart, said};
    use crate::{Measure, PaneId, Rect, State};

    fn reading(width: f32, height: f32) -> Reading {
        Reading {
            pane: PaneId::another(),
            within: Rect::new(0.0, 40.0, width, height),
            under: None,
            shows_the_command: true,
            counts_new_lines: true,
            at_work: None,
            pointed: None,
        }
    }

    fn measure() -> Measure {
        Measure::like(1.0, 8.0, 18.0)
    }

    #[test]
    fn what_is_out_of_sight_is_pressed_where_it_is_shown_and_only_then() {
        let measure = measure();
        let reading = reading(800.0, 400.0);
        let both = OutOfSight {
            command: Some("cargo test"),
            new_lines: 12,
            ..OutOfSight::default()
        };

        let at = |out: &OutOfSight<'_>, x: f32, y: f32| reading.part_at((x, y), out, &measure);

        assert_eq!(at(&both, 760.0, 60.0), Some(ReadingPart::Command));
        assert_eq!(at(&both, 400.0, 412.0), Some(ReadingPart::NewLines));
        assert_eq!(at(&both, 200.0, 60.0), None);
        assert_eq!(at(&both, 400.0, 200.0), None);

        let nothing = OutOfSight::default();

        assert_eq!(at(&nothing, 760.0, 60.0), None);
        assert_eq!(at(&nothing, 400.0, 412.0), None);
    }

    #[test]
    fn the_parts_of_a_command_stay_within_its_pane_and_apart() {
        let measure = measure();
        let long = "cargo run --release -- ".repeat(20);

        for width in [120.0, 200.0, 320.0, 800.0, 2400.0] {
            for command in ["ls", long.as_str()] {
                let out = OutOfSight {
                    command: Some(command),
                    took: "3m 12s",
                    failed_with: Some(130),
                    new_lines: 0,
                };
                let reading = reading(width, 400.0);

                let Some(laid) = reading.command(&out, &measure) else {
                    assert!(width < 200.0, "{width}");

                    continue;
                };

                let parts = [
                    Some(laid.command),
                    laid.took,
                    laid.failure.map(|(at, _)| at),
                ];
                let mut from = laid.pill.x;

                assert!(laid.pill.x >= 0.0 && laid.pill.right() <= width - 14.0);

                for part in parts.into_iter().flatten() {
                    assert!(part.x >= from && part.width > 0.0, "{width} {part:?}");

                    from = part.right();
                }

                assert!(from <= laid.pill.right());
            }
        }
    }

    #[test]
    fn a_command_goes_under_what_lies_in_its_corner() {
        let measure = measure();
        let out = OutOfSight {
            command: Some("cargo test"),
            ..OutOfSight::default()
        };

        let top_under = |under: Option<Rect>| {
            let reading = Reading {
                under,
                ..reading(800.0, 400.0)
            };

            reading.command(&out, &measure).unwrap().pill.y
        };

        let search = Rect::new(344.0, 50.0, 440.0, 38.0);
        let elsewhere = Rect::new(20.0, 50.0, 200.0, 38.0);

        assert_eq!(top_under(None), 54.0);
        assert_eq!(top_under(Some(elsewhere)), 54.0);
        assert!(top_under(Some(search)) > search.bottom());
    }

    #[test]
    fn work_is_told_in_the_corner_under_the_command_and_takes_no_press() {
        let measure = measure();
        let nothing = OutOfSight::default();
        let scrolled = OutOfSight {
            command: Some("cargo test"),
            ..OutOfSight::default()
        };

        for state in [State::Working, State::Waiting, State::Failed] {
            let reading = Reading {
                at_work: Some(state),
                ..reading(800.0, 400.0)
            };

            let (alone, _) = reading.work(&nothing, &measure).unwrap();
            let (below, _) = reading.work(&scrolled, &measure).unwrap();
            let command = reading.command(&scrolled, &measure).unwrap().pill;
            let middle = (alone.x + alone.width / 2.0, alone.y + alone.height / 2.0);

            assert_eq!((alone.y, alone.right()), (54.0, 786.0));
            assert!(below.y > command.bottom());
            assert_eq!(reading.part_at(middle, &nothing, &measure), None);

            for (width, height) in [(60.0, 400.0), (800.0, 30.0)] {
                let small = Reading {
                    within: Rect::new(0.0, 40.0, width, height),
                    ..reading
                };

                assert_eq!(small.work(&nothing, &measure), None, "{width} {height}");
            }
        }

        assert_eq!(reading(800.0, 400.0).work(&nothing, &measure), None);
    }

    #[test]
    fn a_pane_too_low_for_both_shows_no_command() {
        let measure = measure();
        let out = OutOfSight {
            command: Some("cargo test"),
            ..OutOfSight::default()
        };

        assert!(reading(800.0, 60.0).command(&out, &measure).is_none());
        assert!(reading(800.0, 160.0).command(&out, &measure).is_some());
    }

    #[test]
    fn many_lines_are_told_in_a_few_letters() {
        assert_eq!(said(1), "1 new line");
        assert_eq!(said(214), "214 new lines");
        assert_eq!(said(48_213), "48 000 new lines");
    }
}
