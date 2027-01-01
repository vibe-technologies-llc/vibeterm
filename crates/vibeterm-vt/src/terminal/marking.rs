use super::{Scroll, Terminal, searching::SearchOptions};
use crate::{By, Edge, Point, Selection, Span};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sought {
    pub wanted: String,
    pub options: SearchOptions,
    pub is_forward: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    HalfAPageUp,
    HalfAPageDown,
    PageUp,
    PageDown,
    Top,
    Bottom,
    PromptBefore,
    PromptAfter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Picked {
    by: By,
    from: Edge,
    is_held: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Marker {
    pub at: Edge,
    picked: Option<Picked>,
    pub seeks: bool,
    sought: Option<Sought>,
}

impl Terminal {
    pub fn begin_marking(&mut self) {
        let top = self.first_line_seen();
        let last = top + u64::from(self.size().rows.get()) - 1;
        let cursor = self.cursor();

        let at = Edge {
            line: (self.first_line_on_screen() + u64::from(cursor.row)).min(last),
            column: cursor.column,
        };

        self.select_nothing();
        self.marker = Some(Marker {
            at,
            picked: None,
            seeks: false,
            sought: None,
        });
    }

    pub fn end_marking(&mut self) {
        self.marker = None;
    }

    pub fn is_marking(&self) -> bool {
        self.marker.is_some()
    }

    pub fn picks_by(&self) -> Option<By> {
        self.marker.as_ref()?.picked.map(|picked| picked.by)
    }

    pub fn seek_from_the_marker(&mut self) {
        if let Some(marker) = &mut self.marker {
            marker.seeks = true;
        }
    }

    pub fn seek_apart_from_the_marker(&mut self) {
        if let Some(marker) = &mut self.marker {
            marker.seeks = false;
        }
    }

    pub fn what_is_sought(&self) -> Option<Sought> {
        self.marker.as_ref()?.sought.clone()
    }

    pub fn remember_what_is_sought(&mut self, sought: Sought) {
        if let Some(marker) = &mut self.marker {
            marker.sought = Some(sought);
        }
    }

    pub fn pick(&mut self, by: By) {
        let Some(marker) = &mut self.marker else {
            return;
        };

        marker.picked = match marker.picked {
            Some(picked) if picked.by == by && !picked.is_held => None,
            Some(picked) => Some(Picked {
                by,
                is_held: false,
                ..picked
            }),
            None => Some(Picked {
                by,
                from: marker.at,
                is_held: false,
            }),
        };
        self.select_what_is_marked();
    }

    pub fn go_to_the_other_end(&mut self) {
        if let Some(marker) = &mut self.marker
            && let Some(picked) = &mut marker.picked
        {
            std::mem::swap(&mut picked.from, &mut marker.at);
            self.select_what_is_marked();
            self.show_the_match_under_the_marker();
            self.show_the_marker();
        }
    }

    pub fn step_the_marker(&mut self, step: Step, is_held: bool) {
        let Some(at) = self.marker.as_ref().map(|marker| marker.at) else {
            return;
        };
        let to = self.stepped(at, step);

        self.lead_the_marker(to, is_held);
    }

    pub(super) fn lead_the_marker(&mut self, to: Edge, is_held: bool) {
        let Some(marker) = &mut self.marker else {
            return;
        };
        let at = marker.at;

        marker.picked = match marker.picked {
            None if is_held => Some(Picked {
                by: By::Letter,
                from: at,
                is_held,
            }),
            Some(picked) if picked.is_held && !is_held => None,
            picked => picked,
        };

        marker.at = to;
        self.select_what_is_marked();
        self.show_the_match_under_the_marker();
        self.show_the_marker();
    }

    fn stepped(&self, at: Edge, step: Step) -> Edge {
        let first = if self.is_alternate {
            0
        } else {
            self.history.first_line()
        };
        let rows = u64::from(self.size().rows.get());
        let last = self.first_line_on_screen() + rows - 1;
        let columns = self.size().columns.get();

        let on_line = |line: u64| Edge {
            line: line.clamp(first, last),
            ..at
        };

        let to = match step {
            Step::Left if at.column > 0 => Edge {
                column: at.column - 1,
                ..at
            },
            Step::Left if at.line > first => Edge {
                line: at.line - 1,
                column: columns - 1,
            },
            Step::Left => at,

            Step::Right => {
                let column = self.past(self.letter_under(at)).column;

                if column < columns {
                    Edge { column, ..at }
                } else if at.line < last {
                    Edge {
                        line: at.line + 1,
                        column: 0,
                    }
                } else {
                    at
                }
            }

            Step::Up => on_line(at.line.saturating_sub(1)),
            Step::Down => on_line(at.line + 1),
            Step::HalfAPageUp => on_line(at.line.saturating_sub(rows / 2)),
            Step::HalfAPageDown => on_line(at.line + rows / 2),
            Step::PageUp => on_line(at.line.saturating_sub(rows)),
            Step::PageDown => on_line(at.line + rows),
            Step::LineStart => Edge { column: 0, ..at },
            Step::LineEnd => Edge {
                column: self.end_of_text(at.line).unwrap_or(0),
                ..at
            },
            Step::Top => Edge {
                line: first,
                column: 0,
            },

            Step::Bottom => {
                let line = (first..=last)
                    .rev()
                    .find(|line| self.end_of_text(*line).is_some())
                    .unwrap_or(last);

                Edge {
                    line,
                    column: self.end_of_text(line).unwrap_or(0),
                }
            }

            Step::WordLeft => self.word_before(at, first),
            Step::WordRight => self.word_after(at, last),

            Step::PromptBefore => self
                .prompt_before(at.line)
                .map_or(at, |line| Edge { line, column: 0 }),
            Step::PromptAfter => self
                .prompt_after(at.line)
                .map_or(at, |line| Edge { line, column: 0 }),
        };

        self.letter_under(Edge {
            line: to.line.max(first),
            ..to
        })
    }

    pub(super) fn letter_under(&self, at: Edge) -> Edge {
        let is_a_half = self
            .row_of(at.line)
            .and_then(|row| row.cells().get(usize::from(at.column)).copied())
            .is_some_and(|cell| cell.span == Span::SecondHalf);

        Edge {
            column: at.column - u16::from(is_a_half && at.column > 0),
            ..at
        }
    }

    fn end_of_text(&self, line: u64) -> Option<u16> {
        self.row_of(line)?
            .cells()
            .iter()
            .rposition(|cell| !matches!(cell.letter, ' ' | '\0'))
            .and_then(|column| u16::try_from(column).ok())
    }

    fn word_after(&self, at: Edge, last: u64) -> Edge {
        let mut line = at.line;
        let mut is_past_a_word = false;

        while line <= last {
            let Some(whole) = self.whole_line(line) else {
                break;
            };

            for (letter, edge) in &whole.letters {
                if *edge < at {
                    continue;
                }

                if self.is_break(*letter) {
                    is_past_a_word = true;
                } else if is_past_a_word && *edge > at {
                    return *edge;
                }
            }

            is_past_a_word = true;
            line = whole
                .letters
                .last()
                .map_or(line, |(_, edge)| edge.line.max(line))
                + 1;
        }

        at
    }

    fn word_before(&self, at: Edge, first: u64) -> Edge {
        let mut line = at.line;

        loop {
            let Some(whole) = self.whole_line(line) else {
                return at;
            };
            let mut begins = None;

            for (letter, edge) in whole.letters.iter().rev() {
                if *edge >= at {
                    continue;
                }

                if !self.is_break(*letter) {
                    begins = Some(*edge);
                } else if begins.is_some() {
                    break;
                }
            }

            if let Some(begins) = begins {
                return begins;
            }

            let start = whole
                .letters
                .first()
                .map_or(line, |(_, edge)| edge.line.min(line));

            if start <= first {
                return at;
            }

            line = start - 1;
        }
    }

    fn select_what_is_marked(&mut self) {
        let Some(Marker {
            at,
            picked: Some(Picked { by, from, .. }),
            ..
        }) = self.marker
        else {
            self.selection = None;
            return;
        };

        let is_forward = match by {
            By::Block => at.column >= from.column,
            _ => at >= from,
        };
        let point = |edge: Edge, is_past_the_middle| {
            let last = self.past(edge).column - 1;

            Point {
                line: edge.line,
                column: if is_past_the_middle {
                    last
                } else {
                    edge.column
                },
                is_past_the_middle,
            }
        };

        let anchor = point(from, !is_forward);
        let (start, end) = self.grown(by, anchor, point(at, is_forward));

        self.selection = Some(Selection {
            by,
            anchor,
            from: start,
            to: end,
        });
    }

    fn show_the_marker(&mut self) {
        let Some(Marker { at, .. }) = self.marker else {
            return;
        };
        let rows = u64::from(self.size().rows.get());
        let top = self.first_line_seen();
        let on_screen = self.first_line_on_screen();

        let wanted = if at.line < top {
            at.line
        } else if at.line >= top + rows {
            at.line + 1 - rows
        } else {
            return;
        };

        self.scroll(Scroll::To(on_screen.saturating_sub(wanted) as usize));
    }
}
