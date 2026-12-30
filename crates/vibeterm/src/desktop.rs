use std::{
    collections::HashMap,
    future::poll_fn,
    pin::Pin,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    task::Poll,
    thread,
};

use futures_core::Stream;
use parking_lot::Mutex;
use vibeterm_ui::PaneId;
use vibeterm_vt::Urgency;
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedVariant, Variant, message::Type};

use crate::{
    crew,
    news::{News, NoticeClosed, Pressed},
};

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_AT: &str = "/org/freedesktop/Notifications";
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_AT: &str = "/org/freedesktop/portal/desktop";
const PORTAL_SETTINGS: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const COLOUR_SCHEME: &str = "color-scheme";
const LESS_MOTION: &str = "reduced-motion";
const TASKBAR: &str = "com.canonical.Unity.LauncherEntry";
const TASKBAR_AT: &str = "/com/canonical/unity/launcherentry/vibeterm";
const PRESSED: &str = "default";
const BUTTON: &str = "go";
const PREFERS_LIGHT: u32 = 2;
const MOST_REMEMBERED: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub pane: PaneId,
    pub id: Option<String>,
    pub title: String,
    pub body: String,
    pub urgency: Urgency,
    pub is_reported: bool,
    pub is_closed_reported: bool,
    pub is_waited_for: bool,
}

#[derive(Debug)]
enum Asked {
    Show(Notice),
    Close { pane: PaneId, id: String },
    ShowProgress(Option<u8>),
}

#[derive(Debug)]
struct Remembered {
    notice: Notice,
    is_closing: bool,
}

#[derive(Debug, Default)]
struct Shown {
    notices: HashMap<u32, Remembered>,
    tokens: HashMap<u32, String>,
}

#[derive(Clone, Debug)]
pub struct Desktop(Sender<Asked>);

impl Desktop {
    pub fn reached(tell: impl Fn(News) + Send + 'static) -> Self {
        let (asked, asking) = channel();

        crew::set_to(move || {
            let connection = match zbus::block_on(Connection::session()) {
                Ok(connection) => connection,

                Err(error) => {
                    tracing::info!(
                        error = &error as &dyn std::error::Error,
                        "there is no desktop to talk to"
                    );
                    return;
                }
            };
            let shown = Arc::new(Mutex::new(Shown::default()));
            let heard = Arc::clone(&shown);
            let listening = connection.clone();

            thread::spawn(move || {
                if let Err(error) = zbus::block_on(listen(&listening, &heard, &tell)) {
                    tracing::info!(
                        error = &error as &dyn std::error::Error,
                        "the desktop is not listened to"
                    );
                }
            });

            answer(&connection, &shown, &asking);
        });

        Self(asked)
    }

    pub fn show(&self, notice: Notice) {
        let _ = self.0.send(Asked::Show(notice));
    }

    pub fn show_progress(&self, percent: Option<u8>) {
        let _ = self.0.send(Asked::ShowProgress(percent));
    }

    pub fn close(&self, pane: PaneId, id: String) {
        let _ = self.0.send(Asked::Close { pane, id });
    }
}

fn answer(connection: &Connection, shown: &Mutex<Shown>, asking: &Receiver<Asked>) {
    for asked in asking {
        let done = match asked {
            Asked::Show(notice) => zbus::block_on(show(connection, shown, notice)),
            Asked::Close { pane, id } => zbus::block_on(close(connection, shown, pane, &id)),
            Asked::ShowProgress(percent) => zbus::block_on(show_progress(connection, percent)),
        };

        if let Err(error) = done {
            tracing::info!(
                error = &error as &dyn std::error::Error,
                "a notification was not shown"
            );
        }
    }
}

async fn show(connection: &Connection, shown: &Mutex<Shown>, notice: Notice) -> zbus::Result<()> {
    let replaced = notice
        .id
        .as_deref()
        .map_or(0, |id| shown.lock().begin_replacing(notice.pane, id));
    let urgency: u8 = match notice.urgency {
        Urgency::Low => 0,
        Urgency::Normal => 1,
        Urgency::Critical => 2,
    };
    let hints = HashMap::from([
        ("urgency", Variant::from(urgency)),
        ("desktop-entry", Variant::from(crate::app_id())),
    ]);
    let body = escaped(&notice.body);
    let button = if notice.is_waited_for {
        "Answer"
    } else {
        "Go to it"
    };

    let answer = connection
        .call_method(
            Some(NOTIFICATIONS),
            NOTIFICATIONS_AT,
            Some(NOTIFICATIONS),
            "Notify",
            &(
                "vibeterm",
                replaced,
                crate::app_id(),
                notice.title.as_str(),
                body.as_str(),
                [PRESSED, "Go to it", BUTTON, button].as_slice(),
                hints,
                -1_i32,
            ),
        )
        .await?;
    let number: u32 = answer.body().deserialize()?;

    shown.lock().remember(number, notice);
    Ok(())
}

async fn show_progress(connection: &Connection, percent: Option<u8>) -> zbus::Result<()> {
    let share = f64::from(percent.unwrap_or(0)) / 100.0;
    let shown = HashMap::from([
        ("progress", Variant::from(share)),
        ("progress-visible", Variant::from(percent.is_some())),
    ]);

    connection
        .emit_signal(
            None::<&str>,
            TASKBAR_AT,
            TASKBAR,
            "Update",
            &(
                format!("application://{}.desktop", crate::app_id()).as_str(),
                shown,
            ),
        )
        .await
}

async fn close(
    connection: &Connection,
    shown: &Mutex<Shown>,
    pane: PaneId,
    id: &str,
) -> zbus::Result<()> {
    let number = {
        let mut shown = shown.lock();

        let number = shown.number_of(pane, id);

        if let Some(number) = number {
            shown.mark_closing(number);
        }

        number
    };

    if let Some(number) = number {
        connection
            .call_method(
                Some(NOTIFICATIONS),
                NOTIFICATIONS_AT,
                Some(NOTIFICATIONS),
                "CloseNotification",
                &(number,),
            )
            .await?;
    }

    Ok(())
}

async fn listen(
    connection: &Connection,
    shown: &Mutex<Shown>,
    tell: &(impl Fn(News) + Send),
) -> zbus::Result<()> {
    let notified = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(NOTIFICATIONS)
        .path(NOTIFICATIONS_AT)
        .build()?;
    let set = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(PORTAL_SETTINGS)
        .path(PORTAL_AT)
        .build()?;
    let mut notified = MessageStream::for_match_rule(notified, connection, None).await?;
    let mut set = MessageStream::for_match_rule(set, connection, None).await?;

    for key in [COLOUR_SCHEME, LESS_MOTION] {
        if let Some(news) = appearance(connection, key)
            .await
            .and_then(|value| news_of(key, value))
        {
            tell(news);
        }
    }

    loop {
        let next = poll_fn(|context| {
            for stream in [&mut notified, &mut set] {
                if let Poll::Ready(message) = Pin::new(stream).poll_next(context) {
                    return Poll::Ready(message);
                }
            }

            Poll::Pending
        })
        .await;

        let Some(message) = next else {
            return Ok(());
        };

        if let Some(news) = understood(&message?, shown) {
            tell(news);
        }
    }
}

async fn appearance(connection: &Connection, key: &str) -> Option<u32> {
    let answer = connection
        .call_method(
            Some(PORTAL),
            PORTAL_AT,
            Some(PORTAL_SETTINGS),
            "ReadOne",
            &(APPEARANCE, key),
        )
        .await
        .ok()?;
    let body = answer.body();
    let said: OwnedVariant = body.deserialize().ok()?;

    u32::try_from(said).ok()
}

fn news_of(key: &str, value: u32) -> Option<News> {
    match key {
        COLOUR_SCHEME => Some(News::IsDark(value != PREFERS_LIGHT)),
        LESS_MOTION => Some(News::IsStill(value != 0)),
        _ => None,
    }
}

fn understood(message: &Message, shown: &Mutex<Shown>) -> Option<News> {
    let header = message.header();
    let body = message.body();

    match header.member()?.as_str() {
        "SettingChanged" => {
            let (group, key, value): (String, String, OwnedVariant) = body.deserialize().ok()?;

            if group != APPEARANCE {
                return None;
            }

            news_of(&key, u32::try_from(value).ok()?)
        }

        "ActivationToken" => {
            let (number, token): (u32, String) = body.deserialize().ok()?;
            let mut shown = shown.lock();

            if shown.notices.contains_key(&number) {
                shown.tokens.insert(number, token);
            }

            None
        }

        "ActionInvoked" => {
            let (number, _): (u32, String) = body.deserialize().ok()?;

            shown.lock().pressed(number).map(News::Pressed)
        }

        "NotificationClosed" => {
            let (number, _): (u32, u32) = body.deserialize().ok()?;

            shown.lock().closed(number).map(News::NoticeClosed)
        }

        _ => None,
    }
}

impl Shown {
    fn number_of(&self, pane: PaneId, id: &str) -> Option<u32> {
        self.notices
            .iter()
            .find(|(_, entry)| {
                !entry.is_closing
                    && entry.notice.pane == pane
                    && entry.notice.id.as_deref() == Some(id)
            })
            .map(|(number, _)| *number)
    }

    fn begin_replacing(&mut self, pane: PaneId, id: &str) -> u32 {
        let Some(number) = self.number_of(pane, id) else {
            return 0;
        };

        if let Some(entry) = self.notices.get_mut(&number) {
            entry.notice.is_closed_reported = false;
        }

        number
    }

    fn mark_closing(&mut self, number: u32) {
        if let Some(entry) = self.notices.get_mut(&number) {
            entry.is_closing = true;
        }
    }

    fn remember(&mut self, number: u32, notice: Notice) {
        if let Some(id) = notice.id.as_deref() {
            let replaced: Vec<u32> = self
                .notices
                .iter()
                .filter(|(old, entry)| {
                    **old != number
                        && !entry.is_closing
                        && entry.notice.pane == notice.pane
                        && entry.notice.id.as_deref() == Some(id)
                })
                .map(|(old, _)| *old)
                .collect();

            for old in replaced {
                self.notices.remove(&old);
                self.tokens.remove(&old);
            }
        }

        if !self.notices.contains_key(&number)
            && self.notices.len() == MOST_REMEMBERED
            && let Some(oldest) = self.notices.keys().min().copied()
        {
            self.notices.remove(&oldest);
            self.tokens.remove(&oldest);
        }

        self.notices.insert(
            number,
            Remembered {
                notice,
                is_closing: false,
            },
        );
    }

    fn pressed(&mut self, number: u32) -> Option<Pressed> {
        let token = self.tokens.remove(&number);
        let notice = &self.notices.get(&number)?.notice;

        Some(Pressed {
            pane: notice.pane,
            id: notice.id.clone(),
            is_reported: notice.is_reported,
            token,
        })
    }

    fn closed(&mut self, number: u32) -> Option<NoticeClosed> {
        self.tokens.remove(&number);

        let entry = self.notices.remove(&number)?;

        entry.notice.is_closed_reported.then_some(NoticeClosed {
            pane: entry.notice.pane,
            id: entry.notice.id,
        })
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use vibeterm_ui::PaneId;
    use vibeterm_vt::Urgency;

    use super::{Notice, Shown, escaped};
    use crate::news::NoticeClosed;

    fn notice(pane: PaneId, id: Option<&str>, is_closed_reported: bool) -> Notice {
        Notice {
            pane,
            id: id.map(str::to_owned),
            title: "title".to_owned(),
            body: "body".to_owned(),
            urgency: Urgency::Normal,
            is_reported: false,
            is_closed_reported,
            is_waited_for: false,
        }
    }

    #[test]
    fn what_a_program_says_is_never_markup() {
        assert_eq!(escaped("a < b && <b>"), "a &lt; b &amp;&amp; &lt;b&gt;");
    }

    #[test]
    fn a_closed_notice_is_told_only_when_close_reporting_was_asked() {
        let pane = PaneId::another();
        let mut shown = Shown::default();

        shown.remember(1, notice(pane, Some("job"), true));
        shown.remember(2, notice(pane, Some("quiet"), false));
        shown.remember(3, notice(pane, None, true));

        assert_eq!(
            shown.closed(1),
            Some(NoticeClosed {
                pane,
                id: Some("job".to_owned()),
            })
        );
        assert_eq!(shown.closed(2), None);
        assert_eq!(shown.closed(3), Some(NoticeClosed { pane, id: None }));
        assert_eq!(shown.closed(1), None);
    }

    #[test]
    fn a_notice_replaced_by_a_newer_with_the_same_id_is_not_told_as_closed() {
        let pane = PaneId::another();
        let mut shown = Shown::default();

        shown.remember(10, notice(pane, Some("job"), true));

        let replaces = shown.begin_replacing(pane, "job");

        assert_eq!(replaces, 10);
        assert_eq!(shown.closed(10), None);

        shown.remember(11, notice(pane, Some("job"), true));

        assert_eq!(shown.begin_replacing(pane, "job"), 11);

        shown.remember(12, notice(pane, Some("job"), false));

        assert_eq!(shown.closed(11), None);
        assert_eq!(shown.closed(12), None);
    }
}
