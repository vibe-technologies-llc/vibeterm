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
use vibeterm_ui::TabId;
use vibeterm_vt::Urgency;
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedVariant, Variant, message::Type};

use crate::news::{Herald, News, Pressed};

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_AT: &str = "/org/freedesktop/Notifications";
const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PORTAL_AT: &str = "/org/freedesktop/portal/desktop";
const PORTAL_SETTINGS: &str = "org.freedesktop.portal.Settings";
const APPEARANCE: &str = "org.freedesktop.appearance";
const COLOUR_SCHEME: &str = "color-scheme";
const PREFERS_LIGHT: u32 = 2;
const MOST_REMEMBERED: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub tab: TabId,
    pub id: Option<String>,
    pub title: String,
    pub body: String,
    pub urgency: Urgency,
    pub is_reported: bool,
}

#[derive(Debug)]
enum Asked {
    Show(Notice),
    Close { tab: TabId, id: String },
}

#[derive(Debug, Default)]
struct Shown {
    notices: HashMap<u32, Notice>,
    tokens: HashMap<u32, String>,
}

#[derive(Clone, Debug)]
pub struct Desktop(Sender<Asked>);

impl Desktop {
    pub fn reached(herald: &Herald) -> Self {
        let (asked, asking) = channel();
        let herald = herald.clone();

        thread::spawn(move || {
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
                if let Err(error) = zbus::block_on(listen(&listening, &heard, &herald)) {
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

    pub fn close(&self, tab: TabId, id: String) {
        let _ = self.0.send(Asked::Close { tab, id });
    }
}

fn answer(connection: &Connection, shown: &Mutex<Shown>, asking: &Receiver<Asked>) {
    for asked in asking {
        let done = match asked {
            Asked::Show(notice) => zbus::block_on(show(connection, shown, notice)),
            Asked::Close { tab, id } => zbus::block_on(close(connection, shown, tab, &id)),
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
        .and_then(|id| shown.lock().number_of(notice.tab, id))
        .unwrap_or(0);
    let urgency: u8 = match notice.urgency {
        Urgency::Low => 0,
        Urgency::Normal => 1,
        Urgency::Critical => 2,
    };
    let hints = HashMap::from([
        ("urgency", Variant::from(urgency)),
        ("desktop-entry", Variant::from(crate::APP_ID)),
    ]);
    let body = escaped(&notice.body);

    let answer = connection
        .call_method(
            Some(NOTIFICATIONS),
            NOTIFICATIONS_AT,
            Some(NOTIFICATIONS),
            "Notify",
            &(
                "vibeterm",
                replaced,
                crate::APP_ID,
                notice.title.as_str(),
                body.as_str(),
                ["default", "Go to the tab"].as_slice(),
                hints,
                -1_i32,
            ),
        )
        .await?;
    let number: u32 = answer.body().deserialize()?;

    shown.lock().remember(number, notice);
    Ok(())
}

async fn close(
    connection: &Connection,
    shown: &Mutex<Shown>,
    tab: TabId,
    id: &str,
) -> zbus::Result<()> {
    let number = shown.lock().number_of(tab, id);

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
    herald: &Herald,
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

    if let Some(is_dark) = appearance(connection).await {
        herald.tell(News::IsDark(is_dark));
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
            herald.tell(news);
        }
    }
}

async fn appearance(connection: &Connection) -> Option<bool> {
    let answer = connection
        .call_method(
            Some(PORTAL),
            PORTAL_AT,
            Some(PORTAL_SETTINGS),
            "ReadOne",
            &(APPEARANCE, COLOUR_SCHEME),
        )
        .await
        .ok()?;
    let body = answer.body();
    let said: OwnedVariant = body.deserialize().ok()?;

    u32::try_from(said)
        .ok()
        .map(|scheme| scheme != PREFERS_LIGHT)
}

fn understood(message: &Message, shown: &Mutex<Shown>) -> Option<News> {
    let header = message.header();
    let body = message.body();

    match header.member()?.as_str() {
        "SettingChanged" => {
            let (group, key, value): (String, String, OwnedVariant) = body.deserialize().ok()?;

            if group != APPEARANCE || key != COLOUR_SCHEME {
                return None;
            }

            u32::try_from(value)
                .ok()
                .map(|scheme| News::IsDark(scheme != PREFERS_LIGHT))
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
            let mut shown = shown.lock();
            let token = shown.tokens.remove(&number);
            let notice = shown.notices.get(&number)?;

            Some(News::Pressed(Pressed {
                tab: notice.tab,
                id: notice.id.clone(),
                is_reported: notice.is_reported,
                token,
            }))
        }

        "NotificationClosed" => {
            let (number, _): (u32, u32) = body.deserialize().ok()?;
            let mut shown = shown.lock();

            shown.notices.remove(&number);
            shown.tokens.remove(&number);
            None
        }

        _ => None,
    }
}

impl Shown {
    fn number_of(&self, tab: TabId, id: &str) -> Option<u32> {
        self.notices
            .iter()
            .find(|(_, notice)| notice.tab == tab && notice.id.as_deref() == Some(id))
            .map(|(number, _)| *number)
    }

    fn remember(&mut self, number: u32, notice: Notice) {
        if self.notices.len() == MOST_REMEMBERED
            && let Some(oldest) = self.notices.keys().min().copied()
        {
            self.notices.remove(&oldest);
            self.tokens.remove(&oldest);
        }

        self.notices.insert(number, notice);
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::escaped;

    #[test]
    fn what_a_program_says_is_never_markup() {
        assert_eq!(escaped("a < b && <b>"), "a &lt; b &amp;&amp; &lt;b&gt;");
    }
}
