use crate::{Entrance, Icon, Ink, Measure, PaneId, Rect, Size, Sketch};

const PILL: f32 = 28.0;
const FROM_THE_END: f32 = 14.0;
const ASIDE: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadingPart {
    Command,
    NewLines,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub pane: PaneId,
    pub within: Rect,
    pub first_row: Rect,
    pub shows_the_command: bool,
    pub counts_new_lines: bool,
    pub pointed: Option<ReadingPart>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OutOfSight<'a> {
    pub command: Option<&'a str>,
    pub how: &'a str,
    pub has_failed: bool,
    pub new_lines: usize,
}

impl Reading {
    fn command(&self, out: &OutOfSight<'_>) -> Option<Rect> {
        let is_shown = self.shows_the_command && out.command.is_some();

        is_shown.then_some(Rect {
            height: self.first_row.bottom() - self.within.y,
            ..self.within
        })
    }

    fn pill(&self, out: &OutOfSight<'_>, measure: &Measure) -> Option<Rect> {
        if !self.counts_new_lines || out.new_lines == 0 {
            return None;
        }

        let height = measure.of(PILL).max(measure.plain.height);
        let width = measure.width_of(&said(out.new_lines)) + measure.of(2.0 * ASIDE + 20.0);

        Some(Rect::new(
            (self.within.x + (self.within.width - width) / 2.0).round(),
            self.within.bottom() - measure.of(FROM_THE_END) - height,
            width.ceil(),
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

        if holds(self.pill(out, measure)) {
            Some(ReadingPart::NewLines)
        } else if holds(self.command(out)) {
            Some(ReadingPart::Command)
        } else {
            None
        }
    }

    pub fn draw(&self, out: &OutOfSight<'_>, on: &mut Sketch<'_>) {
        if let Some((rect, command)) = self.command(out).zip(out.command) {
            self.draw_the_command(rect, command, out, on);
        }

        if let Some(rect) = self.pill(out, on.measure) {
            self.draw_the_pill(rect, out.new_lines, on);
        }
    }

    fn draw_the_command(
        &self,
        rect: Rect,
        command: &str,
        out: &OutOfSight<'_>,
        on: &mut Sketch<'_>,
    ) {
        let wear = *on.wear;
        let is_pointed = self.pointed == Some(ReadingPart::Command);

        let behind = if is_pointed { wear.lifted } else { wear.raised };

        on.enter(Entrance::Command(self.pane), (0.0, 0.0));
        on.fill(rect, wear.raised, 0.0);
        on.glow(("command", self.pane), rect, behind, 0.0, is_pointed);
        on.fill(
            Rect {
                y: rect.bottom() - on.thin(),
                height: on.thin(),
                ..rect
            },
            wear.line,
            0.0,
        );

        let row = Rect {
            width: (self.first_row.width - on.of(ASIDE)).max(0.0),
            ..self.first_row
        };
        let icon = Rect {
            width: on.of(12.0),
            ..row
        };
        let ink = if out.has_failed {
            wear.danger
        } else {
            wear.faint
        };

        let taken = on.right(row, out.how, Ink::of(ink, behind).small()) + on.of(ASIDE);
        let left = icon.right() + on.of(8.0);

        on.icon_within(icon, 12.0, Icon::Up, ink, behind);
        on.left(
            Rect {
                x: left,
                width: (row.right() - taken - left).max(0.0),
                ..row
            },
            command,
            Ink::of(wear.text, behind).sized(Size::Terminal),
        );
        on.entered();
    }

    fn draw_the_pill(&self, rect: Rect, new_lines: usize, on: &mut Sketch<'_>) {
        let wear = *on.wear;
        let radius = rect.height / 2.0;
        let is_pointed = self.pointed == Some(ReadingPart::NewLines);

        let behind = if is_pointed { wear.lifted } else { wear.raised };

        on.enter(Entrance::NewLines(self.pane), (0.0, 10.0));
        on.card(rect, wear.raised, radius);
        on.glow(("new lines", self.pane), rect, behind, radius, is_pointed);

        let icon = Rect {
            x: rect.x + on.of(ASIDE),
            width: on.of(12.0),
            ..rect
        };
        let left = icon.right() + on.of(8.0);

        on.icon_within(icon, 12.0, Icon::Down, wear.accent_ink, behind);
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
    use crate::{Measure, PaneId, Rect};

    #[test]
    fn what_is_out_of_sight_is_pressed_where_it_is_shown_and_only_then() {
        let measure = Measure::like(1.0, 8.0, 18.0);
        let reading = Reading {
            pane: PaneId::another(),
            within: Rect::new(0.0, 40.0, 800.0, 400.0),
            first_row: Rect::new(8.0, 48.0, 784.0, 18.0),
            shows_the_command: true,
            counts_new_lines: true,
            pointed: None,
        };
        let both = OutOfSight {
            command: Some("cargo test"),
            new_lines: 12,
            ..OutOfSight::default()
        };

        let at = |out: &OutOfSight<'_>, y: f32| reading.part_at((400.0, y), out, &measure);

        assert_eq!(at(&both, 50.0), Some(ReadingPart::Command));
        assert_eq!(at(&both, 412.0), Some(ReadingPart::NewLines));
        assert_eq!(at(&both, 200.0), None);

        let nothing = OutOfSight::default();

        assert_eq!((at(&nothing, 50.0), at(&nothing, 412.0)), (None, None));
    }

    #[test]
    fn many_lines_are_told_in_a_few_letters() {
        assert_eq!(said(1), "1 new line");
        assert_eq!(said(214), "214 new lines");
        assert_eq!(said(48_213), "48 000 new lines");
    }
}
