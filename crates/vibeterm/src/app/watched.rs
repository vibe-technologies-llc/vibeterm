use std::time::{Duration, Instant};

use vibeterm_ui::{Mark, PaneId, Tab, Working};
use vibeterm_vt::{Doing, Need, Progress, Status, Urgency};

use super::{App, Open};
use crate::desktop::Notice;

const LOOKED_AFTER_EVERY: Duration = Duration::from_secs(1);
const SAID_ALREADY: Duration = Duration::from_secs(3);
const OF_ITS_STATE: &str = "vibeterm-state";

#[derive(Clone, Debug, Default)]
pub(super) struct Watched {
    progress: Progress,
    doing: Option<Doing>,
    share: Option<u8>,
    since: Option<Instant>,
    noticed: Option<Instant>,
    had_a_program: bool,
    is_told_of: bool,
}

impl Watched {
    fn working(&self) -> Working {
        match self.doing {
            Some(Doing::Working) => self.share.map_or(Working::Going, Working::Somewhat),
            Some(Doing::Blocked) => Working::Waiting,
            Some(Doing::Failed) => Working::Failed,
            Some(Doing::Done | Doing::Nothing) => Working::Not,

            None => match self.progress {
                Progress::None => Working::Not,
                Progress::Percent(percent) => Working::Somewhat(percent),
                Progress::Failed(_) => Working::Failed,
                Progress::Going => Working::Going,
                Progress::Paused(percent) => Working::Paused(percent),
            },
        }
    }
}

impl App {
    pub(super) fn noticed(&mut self, pane: PaneId) {
        if let Some(open) = self.open.get_mut(&pane) {
            open.watched.noticed = Some(Instant::now());
        }
    }

    pub(super) fn forget_the_notice(&mut self, pane: PaneId) {
        if let Some(open) = self.open.get_mut(&pane)
            && open.watched.is_told_of
        {
            open.watched.is_told_of = false;
            self.house.desktop.close(pane, OF_ITS_STATE.to_owned());
        }
    }

    pub(super) fn take_progress(&mut self, pane: PaneId, progress: Progress) {
        if let Some(Open { watched, .. }) = self.open.get_mut(&pane) {
            watched.progress = progress;

            if watched.doing.is_none() {
                watched.since = match progress {
                    Progress::None | Progress::Failed(_) => None,
                    _ => watched.since.or_else(|| Some(Instant::now())),
                };
            }
        }

        self.show_the_work(pane);
    }

    pub(super) fn take_status(&mut self, pane: PaneId, status: Option<&Status>) {
        let is_looked_at = self.is_looked_at(pane);
        let Some(Open { watched, .. }) = self.open.get_mut(&pane) else {
            return;
        };

        let now = Instant::now();
        let before = watched.doing;
        let doing = status.map(|status| status.doing);
        let since = watched.since;

        watched.doing = doing;
        watched.share = status.and_then(|status| status.progress);
        watched.since = match doing {
            Some(Doing::Working | Doing::Blocked) => since.or(Some(now)),
            _ => None,
        };

        let was_just_noticed = watched
            .noticed
            .is_some_and(|noticed| now - noticed < SAID_ALREADY);
        let mark = match doing {
            Some(Doing::Blocked) => Some(Mark::Waits),
            Some(Doing::Done) => Some(Mark::Done),
            Some(Doing::Failed) => Some(Mark::Failed),
            _ => None,
        };

        if doing != before
            && let Some(told) = self.tabs.pane_mut(pane)
        {
            told.mark = mark.filter(|mark| !is_looked_at || *mark == Mark::Waits);
        }

        self.show_the_work(pane);

        if before == Some(Doing::Blocked) && doing != before {
            self.forget_the_notice(pane);
        }

        let Some(status) = status.filter(|_| doing != before && !is_looked_at) else {
            return;
        };
        let least = Duration::from_secs(self.dress.config.terminal.notify_after.into());
        let took = since.map_or(Duration::ZERO, |since| now - since);

        let is_worth_a_notice = match status.doing {
            Doing::Blocked => true,
            Doing::Done | Doing::Failed => !least.is_zero() && took >= least,
            Doing::Working | Doing::Nothing => false,
        };

        if is_worth_a_notice && !was_just_noticed {
            self.tell_of_a_status(pane, status);
        }

        if !self.is_focused && mark.is_some() {
            self.window.ask_for_attention();
        }
    }

    fn tell_of_a_status(&mut self, pane: PaneId, status: &Status) {
        let app = status.app.clone().unwrap_or_else(|| self.title_of(pane));

        let title = match (status.doing, status.needs) {
            (Doing::Blocked, Some(Need::Permission)) => format!("{app} asks for permission"),
            (Doing::Blocked, Some(Need::Answer)) => format!("{app} has a question"),
            (Doing::Blocked, Some(Need::Login)) => format!("{app} needs you to log in"),
            (Doing::Blocked, None) => format!("{app} waits for you"),
            (Doing::Failed, _) => format!("{app} failed"),
            _ => format!("{app} is done"),
        };

        if let Some(open) = self.open.get_mut(&pane) {
            open.watched.is_told_of = true;
        }

        self.house.desktop.show(Notice {
            pane,
            id: Some(OF_ITS_STATE.to_owned()),
            title,
            body: status
                .message
                .clone()
                .or_else(|| status.title.clone())
                .unwrap_or_default(),
            urgency: Urgency::Normal,
            is_reported: false,
            is_closed_reported: false,
            is_waited_for: status.doing == Doing::Blocked,
        });
    }

    pub(super) fn take_a_commands_end(
        &mut self,
        pane: PaneId,
        line: Option<String>,
        took: Duration,
        code: Option<i32>,
    ) {
        let least = Duration::from_secs(self.dress.config.terminal.notify_after.into());

        if least.is_zero() || took < least || self.is_looked_at(pane) {
            return;
        }

        let has_failed = code.is_some_and(|code| code != 0);
        let title = match code {
            Some(code) if has_failed => format!("Failed with {code} after {}", spoken(took)),
            _ => format!("Done after {}", spoken(took)),
        };

        if let Some(open) = self.open.get_mut(&pane) {
            open.watched.is_told_of = true;
        }

        self.house.desktop.show(Notice {
            pane,
            id: Some(OF_ITS_STATE.to_owned()),
            title,
            body: line.unwrap_or_else(|| self.title_of(pane)),
            urgency: Urgency::Normal,
            is_reported: false,
            is_closed_reported: false,
            is_waited_for: false,
        });
        self.mark(pane, if has_failed { Mark::Failed } else { Mark::Done });
    }

    fn show_the_work(&mut self, pane: PaneId) {
        let Some(Open { shell, watched, .. }) = self.open.get_mut(&pane) else {
            return;
        };

        let working = watched.working();

        watched.had_a_program = working != Working::Not && shell.running().is_some();

        if let Some(told) = self.tabs.pane_mut(pane) {
            told.working = working;
        }

        self.is_stale = true;
        self.looks_after_at = self
            .open
            .values()
            .any(|open| open.watched.had_a_program)
            .then(|| Instant::now() + LOOKED_AFTER_EVERY);
        self.show_the_work_on_the_taskbar();
    }

    fn show_the_work_on_the_taskbar(&mut self) {
        let share = |working: Working| match working {
            Working::Somewhat(percent) | Working::Paused(percent) => Some(percent),
            _ => None,
        };
        let focused = self.tabs.pane(self.tabs.focused().focused());
        let every = self.tabs.open().iter().flat_map(Tab::panes);

        let shown = focused
            .into_iter()
            .chain(every)
            .find_map(|pane| share(pane.working));

        if shown != self.on_the_taskbar {
            self.on_the_taskbar = shown;
            self.house.desktop.show_progress(shown);
        }
    }

    pub(super) fn look_after_the_programs(&mut self, now: Instant) {
        if self.looks_after_at.is_none_or(|due| due > now) {
            return;
        }

        let needs_watch = self.open.values().any(|open| open.watched.had_a_program)
            || self.tabs.focused().is_typing_in_all();

        self.looks_after_at = needs_watch.then(|| now + LOOKED_AFTER_EVERY);

        for Open { shell, watched, .. } in self.open.values() {
            if watched.had_a_program && shell.running().is_none() {
                shell.end_what_was_under_way();
            }
        }

        if self.tabs.focused().is_typing_in_all() && self.panes_that_hear() != self.drawn_hearing {
            self.is_stale = true;
        }
    }
}

fn spoken(took: Duration) -> String {
    let seconds = took.as_secs();

    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds} s"),
        (0, minutes, seconds) => format!("{minutes} min {seconds} s"),
        (hours, minutes, _) => format!("{hours} h {minutes} min"),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use vibeterm_ui::Working;
    use vibeterm_vt::{Doing, Progress};

    use super::{Watched, spoken};

    #[test]
    fn a_state_told_stands_before_a_bare_progress() {
        let watched = Watched {
            progress: Progress::Percent(30),
            ..Watched::default()
        };
        let waiting = Watched {
            doing: Some(Doing::Blocked),
            ..watched.clone()
        };
        let rested = Watched {
            doing: Some(Doing::Nothing),
            ..watched.clone()
        };

        assert_eq!(watched.working(), Working::Somewhat(30));
        assert_eq!(waiting.working(), Working::Waiting);
        assert_eq!(rested.working(), Working::Not);
    }

    #[test]
    fn a_time_is_said_by_its_two_largest_parts() {
        assert_eq!(spoken(Duration::from_secs(9)), "9 s");
        assert_eq!(spoken(Duration::from_secs(72)), "1 min 12 s");
        assert_eq!(spoken(Duration::from_secs(7320)), "2 h 2 min");
    }
}
