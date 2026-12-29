use std::str;

use vibeterm_image::base64;

const LONGEST_REPORT: usize = 4096;
const LONGEST_ID: usize = 128;
const LONGEST_PART: usize = 32;
const DEEPEST: usize = 8;
const LONGEST_KEY: usize = 16;
const LONGEST_APP: usize = 32;
const LONGEST_TITLE: usize = 192;
const LONGEST_MESSAGE: usize = 2048;
const MOST_RECORDS: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Doing {
    Nothing,
    Done,
    Working,
    Failed,
    Blocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Permission,
    Answer,
    Login,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub doing: Doing,
    pub needs: Option<Need>,
    pub progress: Option<u8>,
    pub app: Option<String>,
    pub title: Option<String>,
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Record {
    id: String,
    status: Status,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Report {
    Clear { id: String },
    Kept(Record),
}

#[derive(Clone, Debug, Default)]
pub struct Statuses(Vec<Record>);

impl Statuses {
    pub fn take(&mut self, report: &[u8]) -> bool {
        match Report::read(report) {
            Some(Report::Clear { id }) if id.is_empty() => self.0.clear(),
            Some(Report::Clear { id }) => self.0.retain(|record| !is_within(&record.id, &id)),

            Some(Report::Kept(record)) => {
                self.0.retain(|kept| kept.id != record.id);

                if self.0.len() == MOST_RECORDS {
                    self.0.remove(0);
                }

                self.0.push(record);
            }

            None => return false,
        }

        true
    }

    pub fn forget_what_cannot_go_on(&mut self) {
        self.0
            .retain(|record| !matches!(record.status.doing, Doing::Working | Doing::Blocked));
    }

    pub fn summary(&self) -> Option<Status> {
        let (_, record) = self
            .0
            .iter()
            .enumerate()
            .max_by_key(|(age, record)| (record.status.doing, record.id.is_empty(), *age))?;

        Some(Status {
            app: record
                .status
                .app
                .clone()
                .or_else(|| self.app_above(&record.id)),
            ..record.status.clone()
        })
    }

    fn app_above(&self, id: &str) -> Option<String> {
        self.0
            .iter()
            .filter(|record| {
                record.status.app.is_some() && (record.id.is_empty() || is_within(id, &record.id))
            })
            .max_by_key(|record| record.id.len())
            .and_then(|record| record.status.app.clone())
    }
}

impl Report {
    fn read(report: &[u8]) -> Option<Self> {
        if report.len() > LONGEST_REPORT {
            return None;
        }

        let mut doing = None;
        let mut id = String::new();
        let mut status = Status {
            doing: Doing::Nothing,
            needs: None,
            progress: None,
            app: None,
            title: None,
            message: None,
        };

        for (key, value) in str::from_utf8(report)
            .ok()?
            .split(':')
            .filter_map(|pair| pair.split_once('='))
            .filter(|(key, _)| key.len() <= LONGEST_KEY)
        {
            match key {
                "state" => doing = Some(value),

                "id" => {
                    if !is_an_id(value) {
                        return None;
                    }

                    value.clone_into(&mut id);
                }

                "kind" => {
                    status.needs = match value {
                        "permission" => Some(Need::Permission),
                        "question" => Some(Need::Answer),
                        "auth" => Some(Need::Login),
                        _ => None,
                    };
                }

                "progress" => {
                    status.progress = value
                        .parse()
                        .ok()
                        .filter(|percent: &u8| (0..=100).contains(percent));
                }

                "app" => {
                    if value.is_empty() || value.len() > LONGEST_APP {
                        return None;
                    }

                    status.app = Some(value.to_owned());
                }

                "title" => status.title = Some(text_of(value, LONGEST_TITLE)?),
                "msg" => status.message = Some(text_of(value, LONGEST_MESSAGE)?),
                _ => {}
            }
        }

        status.doing = match doing? {
            "idle" => Doing::Nothing,
            "working" => Doing::Working,
            "done" => Doing::Done,
            "blocked" => Doing::Blocked,
            "error" => Doing::Failed,
            "clear" => return Some(Self::Clear { id }),
            _ => return None,
        };

        if status.doing != Doing::Blocked {
            status.needs = None;
        }

        if !matches!(status.doing, Doing::Working | Doing::Blocked) {
            status.progress = None;
        }

        Some(Self::Kept(Record { id, status }))
    }
}

fn is_within(id: &str, ancestor: &str) -> bool {
    id.strip_prefix(ancestor)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn is_an_id(id: &str) -> bool {
    let is_a_part = |part: &str| {
        (1..=LONGEST_PART).contains(&part.len())
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_.+-".contains(&byte))
    };

    id.len() <= LONGEST_ID && id.split('/').count() <= DEEPEST && id.split('/').all(is_a_part)
}

fn text_of(encoded: &str, most: usize) -> Option<String> {
    let decoded = base64::decoded(encoded.as_bytes()).ok()?;
    let text = String::from_utf8(decoded).ok()?;

    if text.len() > most || text.chars().any(char::is_control) {
        return None;
    }

    Some(
        text.chars()
            .filter(|letter| !turns_or_hides(*letter))
            .collect(),
    )
}

const fn turns_or_hides(letter: char) -> bool {
    matches!(
        letter,
        '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

#[cfg(test)]
mod tests {
    use super::{Doing, MOST_RECORDS, Need, Statuses};

    fn told(reports: &[&str]) -> Statuses {
        let mut statuses = Statuses::default();

        for report in reports {
            statuses.take(report.as_bytes());
        }

        statuses
    }

    #[test]
    fn a_child_that_waits_is_seen_before_the_work_above_it() {
        let statuses = told(&[
            "state=working:app=claude:progress=40",
            "state=blocked:id=agent/one:kind=permission:msg=cnVuIGl0Pw==",
            "state=done:id=agent/two",
        ]);
        let seen = statuses.summary().unwrap();

        assert_eq!(seen.doing, Doing::Blocked);
        assert_eq!(seen.needs, Some(Need::Permission));
        assert_eq!(seen.app.as_deref(), Some("claude"));
        assert_eq!(seen.message.as_deref(), Some("run it?"));
    }

    #[test]
    fn a_clear_takes_what_is_beneath_it_and_one_without_an_id_takes_all() {
        let all = [
            "state=working",
            "state=working:id=a",
            "state=error:id=a/b",
            "state=done:id=ab",
        ];
        let mut statuses = told(&all);

        statuses.take(b"state=clear:id=a");

        assert_eq!(statuses.0.len(), 2);

        statuses.take(b"state=clear");

        assert_eq!(statuses.summary(), None);
    }

    #[test]
    fn a_report_replaces_the_one_before_it_whole() {
        let statuses = told(&["state=blocked:kind=auth:progress=3", "state=blocked"]);
        let seen = statuses.summary().unwrap();

        assert_eq!((seen.needs, seen.progress), (None, None));
    }

    #[test]
    fn a_report_that_breaks_a_limit_is_dropped_whole() {
        for report in [
            "id=a",
            "state=flying",
            "state=done:id=a//b",
            "state=done:id=1/2/3/4/5/6/7/8/9",
            "state=done:msg=G1tt",
            "state=done:msg=!",
            "state=done:app=",
        ] {
            assert_eq!(told(&[report]).summary(), None, "{report}");
        }

        let long = format!("state=done:msg={}", "QUFB".repeat(700));

        assert_eq!(told(&[&long]).summary(), None);
    }

    #[test]
    fn a_prompt_ends_what_was_under_way_and_keeps_how_it_ended() {
        let mut statuses = told(&["state=working:id=a", "state=done:id=b"]);

        statuses.forget_what_cannot_go_on();

        assert_eq!(statuses.summary().unwrap().doing, Doing::Done);
    }

    #[test]
    fn no_more_records_are_kept_than_there_is_room_for() {
        let mut statuses = Statuses::default();

        for number in 0..2 * MOST_RECORDS {
            statuses.take(format!("state=idle:id={number}").as_bytes());
        }

        assert_eq!(statuses.0.len(), MOST_RECORDS);
    }
}
