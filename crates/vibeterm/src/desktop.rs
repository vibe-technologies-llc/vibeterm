use std::{
    collections::{HashMap, VecDeque},
    future::{Future, poll_fn},
    pin::Pin,
    sync::Arc,
    task::{Poll, Waker},
    thread,
    time::Duration,
};

use futures_core::Stream;
use parking_lot::Mutex;
use vibeterm_ui::PaneId;
use vibeterm_vt::Urgency;
use zbus::{
    Connection, MatchRule, Message, MessageStream, OwnedVariant, Variant, connection::Builder,
    message::Type,
};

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
const MOST_WAITING_PER_PANE: usize = 8;
const MOST_CLOSES_PER_PANE: usize = 32;
const MOST_SHOWS_IN_FLIGHT: usize = 16;
const MOST_CLOSES_IN_FLIGHT: usize = 16;
const LONGEST_ANSWER: Duration = Duration::from_secs(5);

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
struct Remembered {
    notice: Notice,
    is_closing: bool,
}

#[derive(Debug, Default)]
struct Shown {
    notices: HashMap<u32, Remembered>,
    tokens: HashMap<u32, String>,
}

#[derive(Default)]
struct Outbox {
    progress: Option<Option<u8>>,
    closes: VecDeque<(PaneId, String)>,
    panes: VecDeque<PaneId>,
    notices: HashMap<PaneId, VecDeque<Notice>>,
    waker: Option<Waker>,
    is_closed: bool,
}

impl Outbox {
    fn push_progress(&mut self, percent: Option<u8>) {
        if self.is_closed {
            return;
        }

        self.progress = Some(percent);
        self.wake();
    }

    fn push_notice(&mut self, notice: Notice) {
        if self.is_closed {
            return;
        }

        let pane = notice.pane;
        let queue = self.notices.entry(pane).or_insert_with(|| {
            self.panes.push_back(pane);
            VecDeque::new()
        });

        if let Some(id) = notice.id.as_deref()
            && let Some(slot) = queue
                .iter_mut()
                .find(|waiting| waiting.id.as_deref() == Some(id))
        {
            *slot = notice;
            self.wake();
            return;
        }

        if queue.len() >= MOST_WAITING_PER_PANE {
            queue.pop_front();
        }

        queue.push_back(notice);
        self.wake();
    }

    fn push_close(&mut self, pane: PaneId, id: String) {
        if self.is_closed {
            return;
        }

        if let Some(queue) = self.notices.get_mut(&pane) {
            queue.retain(|waiting| waiting.id.as_deref() != Some(id.as_str()));

            if queue.is_empty() {
                self.notices.remove(&pane);
                self.panes.retain(|queued| *queued != pane);
            }
        }

        if self
            .closes
            .iter()
            .any(|(queued_pane, queued_id)| *queued_pane == pane && *queued_id == id)
        {
            self.wake();
            return;
        }

        let mut count = self
            .closes
            .iter()
            .filter(|(queued_pane, _)| *queued_pane == pane)
            .count();

        while count >= MOST_CLOSES_PER_PANE {
            let Some(oldest) = self
                .closes
                .iter()
                .position(|(queued_pane, _)| *queued_pane == pane)
            else {
                break;
            };

            self.closes.remove(oldest);
            count -= 1;
        }

        self.closes.push_back((pane, id));
        self.wake();
    }

    fn pop_show(&mut self, busy_panes: &[PaneId]) -> Option<Notice> {
        let index = self
            .panes
            .iter()
            .position(|pane| !busy_panes.contains(pane))?;
        let pane = self.panes.remove(index)?;
        let queue = self.notices.get_mut(&pane)?;
        let notice = queue.pop_front()?;

        if queue.is_empty() {
            self.notices.remove(&pane);
        } else {
            self.panes.push_back(pane);
        }

        Some(notice)
    }

    fn has_show_for_idle(&self, busy_panes: &[PaneId]) -> bool {
        self.panes.iter().any(|pane| !busy_panes.contains(pane))
    }

    fn close(&mut self) {
        self.is_closed = true;
        self.wake();
    }

    fn wake(&mut self) {
        if let Some(waker) = self.waker.take() {
            waker.wake();
        }
    }
}

struct DropHandle(Arc<Mutex<Outbox>>);

impl Drop for DropHandle {
    fn drop(&mut self) {
        self.0.lock().close();
    }
}

#[derive(Clone)]
pub struct Desktop(Arc<DropHandle>);

impl std::fmt::Debug for Desktop {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Desktop").finish_non_exhaustive()
    }
}

impl Desktop {
    pub fn reached(tell: impl Fn(News) + Send + 'static) -> Self {
        let outbox = Arc::new(Mutex::new(Outbox::default()));
        let asking = Arc::clone(&outbox);

        crew::set_to(move || {
            let connection = match zbus::block_on(async {
                Builder::session()
                    .method_timeout(LONGEST_ANSWER)
                    .build()
                    .await
            }) {
                Ok(connection) => connection,

                Err(error) => {
                    tracing::info!(
                        error = &error as &dyn std::error::Error,
                        "there is no desktop to talk to"
                    );
                    asking.lock().close();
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

            zbus::block_on(drive(&asking, &shown, &Bus(&connection)));
        });

        Self(Arc::new(DropHandle(outbox)))
    }

    pub fn show(&self, notice: Notice) {
        self.0.0.lock().push_notice(notice);
    }

    pub fn show_progress(&self, percent: Option<u8>) {
        self.0.0.lock().push_progress(percent);
    }

    pub fn close(&self, pane: PaneId, id: String) {
        self.0.0.lock().push_close(pane, id);
    }
}

trait Backend {
    fn show(
        &self,
        notice: &Notice,
        replaces: u32,
    ) -> Pin<Box<dyn Future<Output = zbus::Result<u32>> + '_>>;

    fn close(&self, number: u32) -> Pin<Box<dyn Future<Output = zbus::Result<()>> + '_>>;

    fn show_progress(
        &self,
        percent: Option<u8>,
    ) -> Pin<Box<dyn Future<Output = zbus::Result<()>> + '_>>;
}

struct Bus<'a>(&'a Connection);

impl Backend for Bus<'_> {
    fn show(
        &self,
        notice: &Notice,
        replaces: u32,
    ) -> Pin<Box<dyn Future<Output = zbus::Result<u32>> + '_>> {
        let urgency: u8 = match notice.urgency {
            Urgency::Low => 0,
            Urgency::Normal => 1,
            Urgency::Critical => 2,
        };
        let title = notice.title.clone();
        let body = escaped(&notice.body);
        let button = if notice.is_waited_for {
            "Answer"
        } else {
            "Go to it"
        };

        Box::pin(async move {
            let hints = HashMap::from([
                ("urgency", Variant::from(urgency)),
                ("desktop-entry", Variant::from(crate::app_id())),
            ]);
            let answer = self
                .0
                .call_method(
                    Some(NOTIFICATIONS),
                    NOTIFICATIONS_AT,
                    Some(NOTIFICATIONS),
                    "Notify",
                    &(
                        "vibeterm",
                        replaces,
                        crate::app_id(),
                        title.as_str(),
                        body.as_str(),
                        [PRESSED, "Go to it", BUTTON, button].as_slice(),
                        hints,
                        -1_i32,
                    ),
                )
                .await?;

            answer.body().deserialize()
        })
    }

    fn close(&self, number: u32) -> Pin<Box<dyn Future<Output = zbus::Result<()>> + '_>> {
        Box::pin(async move {
            self.0
                .call_method(
                    Some(NOTIFICATIONS),
                    NOTIFICATIONS_AT,
                    Some(NOTIFICATIONS),
                    "CloseNotification",
                    &(number,),
                )
                .await?;
            Ok(())
        })
    }

    fn show_progress(
        &self,
        percent: Option<u8>,
    ) -> Pin<Box<dyn Future<Output = zbus::Result<()>> + '_>> {
        Box::pin(async move {
            let share = f64::from(percent.unwrap_or(0)) / 100.0;
            let shown = HashMap::from([
                ("progress", Variant::from(share)),
                ("progress-visible", Variant::from(percent.is_some())),
            ]);

            self.0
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
        })
    }
}

struct InFlightShow<'a> {
    notice: Notice,
    was_closed: bool,
    future: Pin<Box<dyn Future<Output = zbus::Result<u32>> + 'a>>,
}

async fn drive(outbox: &Mutex<Outbox>, shown: &Mutex<Shown>, backend: &impl Backend) {
    let mut shows: Vec<InFlightShow<'_>> = Vec::new();
    let mut closes: Vec<Pin<Box<dyn Future<Output = zbus::Result<()>> + '_>>> = Vec::new();
    let mut progress: Option<Pin<Box<dyn Future<Output = zbus::Result<()>> + '_>>> = None;
    let mut close_numbers: VecDeque<u32> = VecDeque::new();
    let mut busy_panes: Vec<PaneId> = Vec::new();

    poll_fn(|context| {
        loop {
            while closes.len() < MOST_CLOSES_IN_FLIGHT
                && let Some(number) = close_numbers.pop_front()
            {
                shown.lock().mark_closing(number);
                closes.push(backend.close(number));
            }

            {
                let mut waiting = outbox.lock();

                if progress.is_none()
                    && let Some(percent) = waiting.progress.take()
                {
                    progress = Some(backend.show_progress(percent));
                }

                while closes.len() < MOST_CLOSES_IN_FLIGHT
                    && let Some((pane, id)) = waiting.closes.pop_front()
                {
                    for in_flight in &mut shows {
                        if in_flight.notice.pane == pane
                            && in_flight.notice.id.as_deref() == Some(id.as_str())
                        {
                            in_flight.was_closed = true;
                        }
                    }

                    let number = {
                        let mut shown = shown.lock();

                        let number = shown.number_of(pane, &id);

                        if let Some(number) = number {
                            shown.mark_closing(number);
                        }

                        number
                    };

                    if let Some(number) = number {
                        closes.push(backend.close(number));
                    }
                }

                while shows.len() < MOST_SHOWS_IN_FLIGHT {
                    busy_panes.clear();
                    busy_panes.extend(shows.iter().map(|in_flight| in_flight.notice.pane));

                    let Some(notice) = waiting.pop_show(&busy_panes) else {
                        break;
                    };
                    let replaces = notice
                        .id
                        .as_deref()
                        .map_or(0, |id| shown.lock().begin_replacing(notice.pane, id));

                    let future = backend.show(&notice, replaces);

                    shows.push(InFlightShow {
                        notice,
                        was_closed: false,
                        future,
                    });
                }
            }

            let mut made_progress = false;

            if let Some(running) = &mut progress
                && let Poll::Ready(result) = running.as_mut().poll(context)
            {
                log_error(result);
                progress = None;
                made_progress = true;
            }

            let mut index = 0;

            while index < closes.len() {
                if let Poll::Ready(result) = closes[index].as_mut().poll(context) {
                    log_error(result);

                    drop(closes.swap_remove(index));

                    made_progress = true;
                } else {
                    index += 1;
                }
            }

            let mut index = 0;

            while index < shows.len() {
                if let Poll::Ready(result) = shows[index].future.as_mut().poll(context) {
                    let finished = shows.swap_remove(index);

                    match result {
                        Ok(number) => {
                            let mut shown = shown.lock();

                            shown.remember(number, finished.notice);

                            if finished.was_closed {
                                shown.mark_closing(number);
                                close_numbers.push_back(number);
                            }
                        }

                        Err(error) => log_error(Err(error)),
                    }

                    made_progress = true;
                } else {
                    index += 1;
                }
            }

            if made_progress {
                continue;
            }

            let mut waiting = outbox.lock();

            busy_panes.clear();
            busy_panes.extend(shows.iter().map(|in_flight| in_flight.notice.pane));

            let has_work = (progress.is_none() && waiting.progress.is_some())
                || (closes.len() < MOST_CLOSES_IN_FLIGHT
                    && (!close_numbers.is_empty() || !waiting.closes.is_empty()))
                || (shows.len() < MOST_SHOWS_IN_FLIGHT && waiting.has_show_for_idle(&busy_panes));

            if has_work {
                continue;
            }

            if waiting.is_closed
                && shows.is_empty()
                && closes.is_empty()
                && progress.is_none()
                && close_numbers.is_empty()
            {
                return Poll::Ready(());
            }

            waiting.waker = Some(context.waker().clone());
            return Poll::Pending;
        }
    })
    .await;
}

fn log_error(result: zbus::Result<()>) {
    if let Err(error) = result {
        tracing::info!(
            error = &error as &dyn std::error::Error,
            "a notification was not shown"
        );
    }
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
    use std::{
        collections::{HashMap, VecDeque},
        future::{Future, poll_fn},
        pin::{Pin, pin},
        task::{Context, Poll, Waker},
    };

    use parking_lot::Mutex;
    use vibeterm_ui::PaneId;
    use vibeterm_vt::Urgency;

    use super::{
        Backend, MOST_SHOWS_IN_FLIGHT, MOST_WAITING_PER_PANE, Notice, Outbox, Shown, drive, escaped,
    };
    use crate::news::NoticeClosed;

    fn notice(pane: PaneId, id: Option<&str>, title: &str, is_closed_reported: bool) -> Notice {
        Notice {
            pane,
            id: id.map(str::to_owned),
            title: title.to_owned(),
            body: "body".to_owned(),
            urgency: Urgency::Normal,
            is_reported: false,
            is_closed_reported,
            is_waited_for: false,
        }
    }

    #[derive(Default)]
    struct RecordedBackend {
        state: Mutex<RecordedState>,
    }

    #[derive(Default)]
    struct RecordedState {
        next_number: u32,
        held_panes: Vec<PaneId>,
        held_calls: HashMap<u32, Option<u32>>,
        shown_titles: Vec<(PaneId, String, u32)>,
        closed_numbers: Vec<u32>,
        progress: Vec<Option<u8>>,
        in_flight_started: usize,
    }

    impl RecordedBackend {
        fn hold(&self, pane: PaneId) {
            self.state.lock().held_panes.push(pane);
        }

        fn finish_held(&self, call_id: u32, number: u32) {
            if let Some(slot) = self.state.lock().held_calls.get_mut(&call_id) {
                *slot = Some(number);
            }
        }
    }

    impl Backend for RecordedBackend {
        fn show(
            &self,
            notice: &Notice,
            replaces: u32,
        ) -> Pin<Box<dyn Future<Output = zbus::Result<u32>> + '_>> {
            let pane = notice.pane;
            let title = notice.title.clone();
            let mut state = self.state.lock();

            state.in_flight_started += 1;
            state.next_number += 1;

            let call_id = state.next_number;
            let is_held = state.held_panes.contains(&pane);

            if is_held {
                state.held_calls.insert(call_id, None);
            } else {
                state.shown_titles.push((pane, title, replaces));
            }

            drop(state);

            Box::pin(poll_fn(move |_| {
                if !is_held {
                    return Poll::Ready(Ok(call_id));
                }

                let mut state = self.state.lock();

                if let Some(Some(number)) = state.held_calls.get(&call_id).copied() {
                    state.held_calls.remove(&call_id);
                    return Poll::Ready(Ok(number));
                }

                Poll::Pending
            }))
        }

        fn close(&self, number: u32) -> Pin<Box<dyn Future<Output = zbus::Result<()>> + '_>> {
            self.state.lock().closed_numbers.push(number);
            Box::pin(async { Ok(()) })
        }

        fn show_progress(
            &self,
            percent: Option<u8>,
        ) -> Pin<Box<dyn Future<Output = zbus::Result<()>> + '_>> {
            self.state.lock().progress.push(percent);
            Box::pin(async { Ok(()) })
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

        shown.remember(1, notice(pane, Some("job"), "one", true));
        shown.remember(2, notice(pane, Some("quiet"), "two", false));
        shown.remember(3, notice(pane, None, "three", true));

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

        shown.remember(10, notice(pane, Some("job"), "one", true));

        let replaces = shown.begin_replacing(pane, "job");

        assert_eq!(replaces, 10);
        assert_eq!(shown.closed(10), None);

        shown.remember(11, notice(pane, Some("job"), "two", true));

        assert_eq!(shown.begin_replacing(pane, "job"), 11);

        shown.remember(12, notice(pane, Some("job"), "three", false));

        assert_eq!(shown.closed(11), None);
        assert_eq!(shown.closed(12), None);
    }

    #[test]
    fn desktop_outbox_gathers_progress_replaces_by_id_drops_oldest_and_rotates_panes() {
        let first = PaneId::another();
        let second = PaneId::another();
        let mut outbox = Outbox::default();

        outbox.push_progress(Some(10));
        outbox.push_progress(Some(50));
        outbox.push_progress(None);

        assert_eq!(outbox.progress, Some(None));

        outbox.push_notice(notice(first, Some("a"), "first", false));
        outbox.push_notice(notice(first, Some("b"), "second", false));
        outbox.push_notice(notice(first, Some("a"), "updated", false));
        outbox.push_notice(notice(second, Some("x"), "other-1", false));
        outbox.push_notice(notice(second, Some("y"), "other-2", false));

        let popped: Vec<(PaneId, String)> = std::iter::from_fn(|| outbox.pop_show(&[]))
            .map(|notice| (notice.pane, notice.title))
            .collect();

        assert_eq!(
            popped,
            [
                (first, "updated".to_owned()),
                (second, "other-1".to_owned()),
                (first, "second".to_owned()),
                (second, "other-2".to_owned()),
            ]
        );

        for number in 0..(MOST_WAITING_PER_PANE + 4) {
            outbox.push_notice(notice(first, None, &format!("n{number}"), false));
        }

        let kept: Vec<String> = std::iter::from_fn(|| outbox.pop_show(&[]))
            .map(|notice| notice.title)
            .collect();
        let expected: Vec<String> = (4..(MOST_WAITING_PER_PANE + 4))
            .map(|number| format!("n{number}"))
            .collect();

        assert_eq!(kept, expected);
    }

    #[test]
    fn a_hung_or_flooding_pane_does_not_delay_other_panes_close_or_progress() {
        let flooding = PaneId::another();
        let calm = PaneId::another();
        let outbox = Mutex::new(Outbox::default());
        let shown = Mutex::new(Shown::default());
        let backend = RecordedBackend::default();

        shown
            .lock()
            .remember(99, notice(calm, Some("old"), "old", false));
        backend.hold(flooding);

        let mut driver = pin!(drive(&outbox, &shown, &backend));
        let mut context = Context::from_waker(Waker::noop());

        for number in 0..500 {
            outbox
                .lock()
                .push_notice(notice(flooding, None, &format!("spam-{number}"), false));
        }

        assert!(matches!(driver.as_mut().poll(&mut context), Poll::Pending));
        assert_eq!(
            outbox
                .lock()
                .notices
                .get(&flooding)
                .map_or(0, VecDeque::len),
            MOST_WAITING_PER_PANE - 1
        );

        outbox
            .lock()
            .push_notice(notice(calm, Some("hi"), "calm", false));
        outbox.lock().push_close(calm, "old".to_owned());
        outbox.lock().push_progress(Some(42));

        assert!(matches!(driver.as_mut().poll(&mut context), Poll::Pending));

        let state = backend.state.lock();

        assert_eq!(state.shown_titles, [(calm, "calm".to_owned(), 0)]);
        assert_eq!(state.closed_numbers, [99]);
        assert_eq!(state.progress, [Some(42)]);
        assert_eq!(state.held_calls.len(), 1);
    }

    #[test]
    fn a_notice_closed_before_its_answer_arrives_is_closed_once_it_does() {
        let pane = PaneId::another();
        let outbox = Mutex::new(Outbox::default());
        let shown = Mutex::new(Shown::default());
        let backend = RecordedBackend::default();

        backend.hold(pane);

        let mut driver = pin!(drive(&outbox, &shown, &backend));
        let mut context = Context::from_waker(Waker::noop());

        outbox
            .lock()
            .push_notice(notice(pane, Some("job"), "working", true));

        assert!(matches!(driver.as_mut().poll(&mut context), Poll::Pending));
        assert!(backend.state.lock().closed_numbers.is_empty());

        outbox.lock().push_close(pane, "job".to_owned());

        assert!(matches!(driver.as_mut().poll(&mut context), Poll::Pending));
        assert!(backend.state.lock().closed_numbers.is_empty());

        backend.finish_held(1, 77);

        assert!(matches!(driver.as_mut().poll(&mut context), Poll::Pending));
        assert_eq!(backend.state.lock().closed_numbers, [77]);
        assert_eq!(
            shown.lock().closed(77),
            Some(NoticeClosed {
                pane,
                id: Some("job".to_owned()),
            })
        );
    }

    #[test]
    fn a_desktop_that_never_answers_bounds_both_in_flight_and_waiting_notices() {
        let outbox = Mutex::new(Outbox::default());
        let shown = Mutex::new(Shown::default());
        let backend = RecordedBackend::default();

        let panes: Vec<PaneId> = (0..(MOST_SHOWS_IN_FLIGHT + 10))
            .map(|_| PaneId::another())
            .collect();

        for pane in &panes {
            backend.hold(*pane);

            for number in 0..50 {
                outbox
                    .lock()
                    .push_notice(notice(*pane, None, &format!("n{number}"), false));
            }
        }

        let mut driver = pin!(drive(&outbox, &shown, &backend));
        let mut context = Context::from_waker(Waker::noop());

        assert!(matches!(driver.as_mut().poll(&mut context), Poll::Pending));
        assert_eq!(backend.state.lock().in_flight_started, MOST_SHOWS_IN_FLIGHT);
        assert!(
            outbox
                .lock()
                .notices
                .values()
                .all(|queue| queue.len() <= MOST_WAITING_PER_PANE)
        );
    }
}
