use std::{collections::VecDeque, str, time::Instant};

use vibeterm_image::base64;

use super::{Terminal, commands::without_percents};
use crate::{
    Attributes, By, Colour, CommandSeen, Edge, Ended, Event, Progress, Scroll, row::Marks,
};

const LONGEST_LINE: usize = 512;

#[derive(Clone, Debug, Default)]
pub(super) struct Running {
    line: Option<String>,
    command: u32,
    since: Option<Instant>,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Commands {
    kept: VecDeque<String>,
    last: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Prompt {
    line: u64,
    takes_clicks: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    ByAClick { row: u16, column: u16 },
    ByKeys { left: usize, right: usize },
}

impl Commands {
    fn keep(&mut self, line: String) -> u32 {
        const MOST: usize = 1000;
        const LONGEST: usize = 8192;

        if line.trim().is_empty() || line.len() > LONGEST {
            return 0;
        }

        if self.kept.len() == MOST {
            self.kept.pop_front();
        }

        self.kept.push_back(line);
        self.last += 1;
        self.last
    }

    fn named(&self, command: u32) -> Option<&str> {
        let from_the_end = usize::try_from(self.last.checked_sub(command)?).ok()?;
        let place = self.kept.len().checked_sub(from_the_end + 1)?;

        self.kept.get(place).map(String::as_str)
    }
}

impl Terminal {
    pub(super) fn mark_the_shells_step(&mut self, step: &str) {
        let mut parts = step.split(';');

        let what = parts.next().unwrap_or_default();
        let said = |wanted: &str| {
            step.split(';')
                .filter_map(|part| part.split_once('='))
                .find(|(key, _)| *key == wanted)
                .map(|(_, value)| value)
        };

        match what {
            "A" | "N" if !matches!(said("k"), Some("c" | "s" | "r")) => {
                if self.running.since.take().is_some() {
                    self.mark_the_last_prompt(Marks::PROMPT);
                }

                self.mark_the_row(Marks::PROMPT);
                self.has_been_prompted = true;
                self.prompt = Some(Prompt {
                    line: self.first_line_on_screen() + u64::from(self.cursor().row),
                    takes_clicks: matches!(said("click_events"), Some("1")),
                });
                self.statuses.forget_what_cannot_go_on();
                self.tell_what_goes_on();
                self.progress_to(Progress::None);
            }

            "C" => {
                let whole = said("cmdline_url")
                    .map(|line| without_percents(line.as_bytes()))
                    .and_then(|line| String::from_utf8(line).ok());
                let command = whole.clone().map_or(0, |whole| self.commands.keep(whole));

                self.prompt = None;
                self.mark_the_row(Marks::output_of(command));
                self.mark_the_last_prompt(Marks::RUNNING);
                self.running = Running {
                    line: whole
                        .or_else(|| said("cmdline").map(str::to_owned))
                        .map(|line| super::commands::shown(&line, LONGEST_LINE)),
                    command,
                    since: Some(Instant::now()),
                };
            }

            "D" => {
                let code = parts.next().and_then(|code| code.parse::<i32>().ok());
                let running = std::mem::take(&mut self.running);

                let Some(since) = running.since else {
                    return;
                };

                let took = since.elapsed();

                self.mark_the_last_prompt(Marks::ended(Ended {
                    code: code.unwrap_or(0),
                    tenths: u32::try_from(took.as_millis() / 100).unwrap_or(u32::MAX),
                }));
                self.tell(Event::CommandEnded {
                    line: running.line,
                    took,
                    code,
                });
            }

            _ => {}
        }
    }

    pub fn reach(&self, to: Edge) -> Option<Reach> {
        let prompt = self.prompt.filter(|_| !self.is_alternate)?;
        let on_screen = self.first_line_on_screen();
        let cursor = self.cursor();
        let row = u16::try_from(to.line.checked_sub(on_screen)?).ok()?;

        let at = Edge {
            line: on_screen + u64::from(cursor.row),
            column: cursor.column,
        };

        if to.line < prompt.line || to == at {
            return None;
        }

        if prompt.takes_clicks {
            return Some(Reach::ByAClick {
                row,
                column: to.column,
            });
        }

        let letters = self.whole_line(at.line)?.letters;
        let first = letters.first()?.1.line;
        let last = letters.last()?.1.line;

        if !(first..=last).contains(&to.line) {
            return None;
        }

        let place = |edge: Edge| letters.partition_point(|(_, letter)| *letter < edge);
        let here = place(at);
        let there = place(to);

        if there < here {
            return Some(Reach::ByKeys {
                left: here - there,
                right: 0,
            });
        }

        let written = letters
            .iter()
            .rposition(|(letter, _)| !matches!(letter, ' ' | '\0'))
            .map_or(0, |last| last + 1);
        let right = there.min(written).saturating_sub(here);
        let is_only_suggested = letters[here..written.max(here)]
            .iter()
            .all(|(_, edge)| self.is_a_suggestion(*edge));

        (right > 0 && !is_only_suggested).then_some(Reach::ByKeys { left: 0, right })
    }

    pub fn is_at_the_end_of_the_line(&self) -> bool {
        let cursor = self.cursor();
        let row = self.grid().whole_row(cursor.row);

        !row.goes_on
            && row.cells()[usize::from(cursor.column)..]
                .iter()
                .all(|cell| matches!(cell.letter, ' ' | '\0'))
    }

    pub fn asked_on_the_line(&self) -> Option<(u64, String)> {
        let cursor = self.cursor();
        let row = self.main.grid.whole_row(cursor.row);

        let last = row.cells()[..usize::from(cursor.column)]
            .iter()
            .rfind(|cell| !matches!(cell.letter, ' ' | '\0'))?;

        if self.is_alternate || !matches!(last.letter, ':' | '：' | '*') {
            return None;
        }

        let first = (0..cursor.row)
            .rev()
            .take_while(|row| self.main.grid.whole_row(*row).goes_on)
            .last()
            .unwrap_or(cursor.row);
        let mut said: String = (first..cursor.row)
            .map(|row| self.main.grid.whole_row(row).text_in(0..u16::MAX))
            .collect();

        said.push_str(&row.text_in(0..cursor.column));
        Some((self.first_line_on_screen() + u64::from(first), said))
    }

    fn is_a_suggestion(&self, at: Edge) -> bool {
        const GREY: Colour = Colour::indexed(8);

        self.row_of(at.line)
            .and_then(|row| row.cells().get(usize::from(at.column)).copied())
            .is_some_and(|cell| {
                cell.letter == ' '
                    || cell.foreground == GREY
                    || cell.attributes.has(Attributes::DIM)
            })
    }

    pub(super) fn prompt_before(&self, line: u64) -> Option<u64> {
        if self.is_alternate {
            return None;
        }

        self.marked_before(line, Marks::PROMPT)
    }

    pub(super) fn prompt_after(&self, line: u64) -> Option<u64> {
        let end = self.first_line_on_screen() + u64::from(self.settings.size.rows.get());

        (line + 1..end)
            .filter(|_| !self.is_alternate)
            .find(|line| self.is_marked(*line, Marks::PROMPT))
    }

    pub(super) fn take_status(&mut self, report: &[u8], ending: &str) {
        const UNDERSTOOD: &str =
            "states=idle,working,done,blocked,error:kinds=permission,question,auth";

        if report == b"?" {
            self.reply(&format!("\x1b]7501;?:{UNDERSTOOD}{ending}"));
        } else if self.statuses.take(report) {
            self.tell_what_goes_on();
        }
    }

    pub fn end_what_was_under_way(&mut self) {
        self.statuses.forget_what_cannot_go_on();
        self.tell_what_goes_on();
        self.progress_to(Progress::None);
    }

    pub(super) fn progress_to(&mut self, progress: Progress) {
        if self.progress != progress {
            self.progress = progress;
            self.tell(Event::Progressed(progress));
        }
    }

    pub(super) fn tell_what_goes_on(&mut self) {
        let status = self.statuses.summary();

        if status != self.status {
            self.status.clone_from(&status);
            self.tell(Event::StatusChanged(status));
        }
    }

    fn mark_the_row(&mut self, mark: Marks) {
        if self.is_alternate {
            return;
        }

        let row = self.cursor().row;

        self.main.grid.row_mut(row).marks.add(mark);
    }

    fn mark_the_last_prompt(&mut self, how: Marks) {
        if self.is_alternate {
            return;
        }

        let on_screen = (0..=self.cursor().row)
            .rev()
            .find(|row| self.main.grid.whole_row(*row).marks.has(Marks::PROMPT));

        match on_screen {
            Some(row) => self.main.grid.row_mut(row).marks.end_with(how),
            None => self.history.end_the_last_prompt_with(how),
        }
    }

    pub fn go_to_a_prompt(&mut self, is_older: bool) -> bool {
        if self.is_alternate {
            return false;
        }

        let top = self.first_line_seen();
        let on_screen = self.first_line_on_screen();

        let found = if is_older {
            self.marked_before(top, Marks::PROMPT)
        } else {
            (top + 1..on_screen).find(|line| self.is_marked(*line, Marks::PROMPT))
        };

        match found {
            Some(line) => self.scroll(Scroll::To(on_screen.saturating_sub(line) as usize)),
            None if is_older => return false,
            None => self.scroll(Scroll::ToTheBottom),
        }

        true
    }

    pub fn select_the_last_output(&mut self) -> bool {
        let Some((from, to)) = self.last_output() else {
            return false;
        };

        self.select_between(from, to, By::Letter);
        true
    }

    pub fn text_of_the_last_output(&self) -> Option<String> {
        self.text_of(self.last_output()?)
    }

    pub fn select_the_output_at(&mut self, line: u64) -> bool {
        let Some((from, to)) = self.output_at(line) else {
            return false;
        };

        self.select_between(from, to, By::Letter);
        true
    }

    pub fn text_of_the_output_at(&self, line: u64) -> Option<String> {
        self.text_of(self.output_at(line)?)
    }

    fn text_of(&self, (from, to): (Edge, Edge)) -> Option<String> {
        self.text_between(from, to, By::Letter)
            .map(|text| text.trim_end().to_owned())
            .filter(|text| !text.is_empty())
    }

    pub(super) fn last_output(&self) -> Option<(Edge, Edge)> {
        if self.is_alternate {
            return None;
        }

        let rows = u64::from(self.settings.size.rows.get());
        let end = if self.is_scrolled_back() {
            self.first_line_seen() + rows
        } else {
            self.first_line_on_screen() + u64::from(self.cursor().row) + 1
        };

        let started = self.marked_before(end, Marks::OUTPUT)?;

        self.output_from(started)
    }

    pub fn output_at(&self, line: u64) -> Option<(Edge, Edge)> {
        if self.is_alternate {
            return None;
        }

        let last = self.first_line_on_screen() + u64::from(self.cursor().row);
        let prompt = self.marked_before(line + 1, Marks::PROMPT);

        let started = self
            .marked_before(line + 1, Marks::OUTPUT)
            .filter(|output| prompt.is_none_or(|prompt| *output > prompt))
            .or_else(|| {
                (line + 1..=last)
                    .take_while(|line| !self.is_marked(*line, Marks::PROMPT))
                    .find(|line| self.is_marked(*line, Marks::OUTPUT))
            })?;

        self.output_from(started).filter(|_| line <= last)
    }

    pub fn has_been_prompted(&self) -> bool {
        self.has_been_prompted
    }

    pub fn command_running(&self) -> Option<&str> {
        self.running.since?;
        self.commands.named(self.running.command)
    }

    pub fn is_at_a_prompt(&self) -> bool {
        self.commands.last > 0 && self.running.since.is_none() && !self.is_alternate
    }

    pub fn command_of_the_output_at(&self, line: u64) -> Option<&str> {
        let (from, _) = self.output_at(line)?;

        self.commands.named(self.marks_of(from.line)?.command)
    }

    pub(super) fn output_begun_above(&self, line: u64) -> Option<u64> {
        if self.is_alternate {
            return None;
        }

        let begun = self.marked_before(line + 1, Marks::OUTPUT)?;
        let is_over = self
            .marked_before(line + 1, Marks::PROMPT)
            .is_some_and(|prompt| prompt >= begun);

        (!is_over && begun > self.history.first_line()).then_some(begun)
    }

    pub(super) fn command_seen(&self, output: u64) -> Option<CommandSeen> {
        let begins = self
            .marked_before(output, Marks::PROMPT)
            .unwrap_or(output - 1);
        let known = self
            .marks_of(output)
            .and_then(|marks| self.commands.named(marks.command))
            .map(|line| super::commands::shown(line, LONGEST_LINE));

        let text = known.or_else(|| {
            let row = self.row_of(output - 1)?;

            Some(row.text_in(0..u16::MAX).trim().to_owned())
        })?;

        (!text.is_empty()).then(|| CommandSeen {
            begins,
            text,
            ended: self.ended_at(begins),
            output,
        })
    }

    pub(super) fn ended_at(&self, prompt: u64) -> Option<Ended> {
        self.marks_of(prompt)?.how_it_ended()
    }

    pub fn go_to_the_line(&mut self, line: u64) {
        let on_screen = self.first_line_on_screen();

        self.scroll(Scroll::To(on_screen.saturating_sub(line) as usize));
    }

    pub fn command_out_of_sight(&self) -> Option<CommandSeen> {
        self.is_scrolled_back()
            .then(|| self.output_begun_above(self.first_line_seen()))
            .flatten()
            .and_then(|output| self.command_seen(output))
    }

    pub fn line_of_the_last_output(&self) -> Option<u64> {
        self.last_output().map(|(from, _)| from.line)
    }

    fn output_from(&self, started: u64) -> Option<(Edge, Edge)> {
        let last = self.first_line_on_screen() + u64::from(self.cursor().row);
        let says_nothing = self.is_marked(started, Marks::PROMPT);

        if says_nothing {
            return None;
        }

        let ended = (started + 1..=last)
            .find(|line| self.is_marked(*line, Marks::PROMPT))
            .unwrap_or(last + 1);

        Some((
            Edge {
                line: started,
                column: 0,
            },
            Edge {
                line: ended - 1,
                column: self.settings.size.columns.get(),
            },
        ))
    }

    pub(super) fn failed_lines(&self) -> impl Iterator<Item = u64> {
        let on_screen = (0..self.settings.size.rows.get())
            .rev()
            .filter(|row| self.main.grid.whole_row(*row).marks.has(Marks::FAILED))
            .map(|row| self.history.end() + u64::from(row));

        on_screen.chain(self.history.failed().rev())
    }

    fn marked_before(&self, end: u64, mark: Marks) -> Option<u64> {
        (self.history.end()..end)
            .rev()
            .find(|line| self.is_marked(*line, mark))
            .or_else(|| self.history.last_marked_before(end, mark))
    }

    fn is_marked(&self, line: u64, mark: Marks) -> bool {
        self.marks_of(line).is_some_and(|marks| marks.has(mark))
    }

    fn marks_of(&self, line: u64) -> Option<Marks> {
        match line.checked_sub(self.history.end()) {
            None => self.history.row(line).map(|row| row.marks()),

            Some(row) => u16::try_from(row)
                .ok()
                .filter(|row| *row < self.settings.size.rows.get())
                .map(|row| self.main.grid.whole_row(row).marks),
        }
    }

    pub(super) fn do_what_iterm_does(&mut self, command: &[u8], ending: &str) {
        let place = command.iter().position(|byte| *byte == b'=');
        let (name, value) = match place {
            Some(place) => (&command[..place], &command[place + 1..]),
            None => (command, &[][..]),
        };

        match name {
            b"File" => self.take_a_file(value),
            b"MultipartFile" => self.await_a_file(value),
            b"FilePart" => self.take_part_of_a_file(value),
            b"FileEnd" => self.end_the_file(),
            b"SetMark" => self.mark_the_row(Marks::PROMPT),
            b"ClearScrollback" => self.clear_history(),
            b"CurrentDir" => self.go_to_path(value),
            b"RequestAttention" if value != b"no" => self.tell(Event::Rang),

            b"Copy" => {
                if let Some(text) = value
                    .strip_prefix(b":")
                    .and_then(|text| base64::decoded(text).ok())
                {
                    self.tell(Event::Copied {
                        to: crate::Clipboard::Clipboard,
                        text: String::from_utf8_lossy(&text).into_owned(),
                    });
                }
            }

            b"ReportCellSize" => {
                let cell = self.settings.cell;

                self.reply(&format!(
                    "\x1b]1337;ReportCellSize={}.0;{}.0;1.0{ending}",
                    cell.height, cell.width
                ));
            }

            _ => {}
        }
    }
}
