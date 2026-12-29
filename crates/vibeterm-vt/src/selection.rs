use std::ops::{Range, RangeInclusive};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    pub line: u64,
    pub column: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub line: u64,
    pub column: u16,
    pub is_past_the_middle: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum By {
    #[default]
    Letter,
    Word,
    Line,
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub(crate) by: By,
    pub(crate) anchor: Point,
    pub(crate) from: Edge,
    pub(crate) to: Edge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub from: Edge,
    pub to: Edge,
}

impl Point {
    pub(crate) fn edge(self) -> Edge {
        Edge {
            line: self.line,
            column: self.column + u16::from(self.is_past_the_middle),
        }
    }
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.from == self.to || self.by == By::Block && self.from.column == self.to.column
    }

    pub fn first_line(&self) -> u64 {
        self.from.line
    }

    pub(crate) fn touches(&self, lines: &RangeInclusive<u64>) -> bool {
        self.from.line <= *lines.end() && self.to.line >= *lines.start()
    }

    pub(crate) fn on(&self, line: u64, columns: u16) -> Option<Range<u16>> {
        if self.by == By::Block {
            let left = self.from.column.min(self.to.column);
            let right = self.from.column.max(self.to.column).min(columns);

            return (self.from.line..=self.to.line)
                .contains(&line)
                .then_some(left..right)
                .filter(|range| !range.is_empty());
        }

        between(self.from, self.to, line, columns)
    }
}

impl Match {
    pub(crate) fn on(&self, line: u64, columns: u16) -> Option<Range<u16>> {
        between(self.from, self.to, line, columns)
    }
}

fn between(from: Edge, to: Edge, line: u64, columns: u16) -> Option<Range<u16>> {
    if !(from.line..=to.line).contains(&line) {
        return None;
    }

    let start = if line == from.line { from.column } else { 0 };
    let end = if line == to.line { to.column } else { columns };

    Some(start..end.min(columns)).filter(|range| !range.is_empty())
}
