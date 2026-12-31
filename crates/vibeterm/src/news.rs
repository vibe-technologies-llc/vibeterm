#[cfg(test)]
use std::time::Duration;
use std::{collections::VecDeque, path::PathBuf, sync::Arc, time::Instant};

use parking_lot::{Condvar, Mutex};
use vibeterm_ui::{Host, PaneId, TabId};
use vibeterm_vt::Event;
use vibeterm_wayland::Waker;

use crate::{
    app::Moved, error::Error, house::WindowId, loaded::Loaded, scrollback::ScrollbackReady,
    searching::Everywhere, seeking::Sought, telling::ToldOrder,
};

const MOST_NOTICES_PER_PANE: usize = 8;
const MOST_CLOSES_PER_PANE: usize = 32;
const MOST_COMMANDS_PER_PANE: usize = 8;
const MOST_TOLD: usize = 32;

#[derive(Debug)]
pub enum News {
    Said {
        pane: PaneId,
        event: Event,
    },
    Ended {
        pane: PaneId,
        code: Option<i32>,
    },
    Asks {
        pane: PaneId,
        asked: Option<Asked>,
    },
    HidesInput(PaneId),
    FolderChanged {
        pane: PaneId,
    },
    FolderFound {
        pane: PaneId,
    },
    FolderForOpen {
        serial: u64,
        folder: Option<PathBuf>,
    },
    IsOn {
        pane: PaneId,
        host: Option<Host>,
    },
    Found {
        pane: PaneId,
        serial: u64,
        found: Option<usize>,
    },
    FoundEverywhere(Box<Everywhere>),
    Sought(Box<Sought>),
    Scrollback(Box<ScrollbackReady>),
    Saved(Box<Loaded>),
    IsDark(bool),
    IsStill(bool),
    IsReadAloud(bool),
    Pressed(Pressed),
    NoticeClosed(NoticeClosed),
    IsOpaque,
    CannotDraw(Error),
    HandOver {
        tab: TabId,
        to: WindowId,
    },
    HasGone(TabId),
    CameIn(Box<Moved>),
    IsHidden(bool),
    IsHeard(bool),
    HasChanged,
    AskedFor(u64),
    HandedOver {
        at: Instant,
    },
    Told(Box<ToldOrder>),
}

impl News {
    pub fn pane(&self) -> Option<PaneId> {
        match self {
            Self::Said { pane, .. }
            | Self::Ended { pane, .. }
            | Self::Asks { pane, .. }
            | Self::HidesInput(pane)
            | Self::IsOn { pane, .. }
            | Self::FolderChanged { pane }
            | Self::FolderFound { pane }
            | Self::NoticeClosed(NoticeClosed { pane, .. }) => Some(*pane),

            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub by: String,
    pub said: String,
    pub line: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pressed {
    pub pane: PaneId,
    pub id: Option<String>,
    pub is_reported: bool,
    pub token: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeClosed {
    pub pane: PaneId,
    pub id: Option<String>,
}

#[derive(Debug, Default)]
pub struct Queue {
    items: VecDeque<News>,
}

impl Queue {
    pub fn push(&mut self, news: News) {
        if let Some(slot) = self
            .items
            .iter_mut()
            .find(|waiting| is_same_singleton(waiting, &news))
        {
            *slot = news;
            return;
        }

        match &news {
            News::Said {
                pane,
                event: Event::Notified(notification),
            } => {
                let pane = *pane;

                if let Some(id) = notification.id.as_deref()
                    && let Some(slot) = self.items.iter_mut().find(|waiting| {
                        matches!(
                            waiting,
                            News::Said {
                                pane: waiting_pane,
                                event: Event::Notified(other),
                            } if *waiting_pane == pane && other.id.as_deref() == Some(id)
                        )
                    })
                {
                    *slot = news;
                    return;
                }

                self.drop_oldest_beyond(MOST_NOTICES_PER_PANE - 1, |waiting| {
                    matches!(
                        waiting,
                        News::Said {
                            pane: waiting_pane,
                            event: Event::Notified(_),
                        } if *waiting_pane == pane
                    )
                });
            }

            News::Said {
                pane,
                event: Event::NotificationClosed { id },
            } => {
                let pane = *pane;
                let id = id.clone();

                self.items.retain(|waiting| {
                    !matches!(
                        waiting,
                        News::Said {
                            pane: waiting_pane,
                            event: Event::Notified(other),
                        } if *waiting_pane == pane && other.id.as_deref() == Some(id.as_str())
                    )
                });

                if self.items.iter().any(|waiting| {
                    matches!(
                        waiting,
                        News::Said {
                            pane: waiting_pane,
                            event: Event::NotificationClosed { id: other },
                        } if *waiting_pane == pane && *other == id
                    )
                }) {
                    return;
                }

                self.drop_oldest_beyond(MOST_CLOSES_PER_PANE - 1, |waiting| {
                    matches!(
                        waiting,
                        News::Said {
                            pane: waiting_pane,
                            event: Event::NotificationClosed { .. },
                        } if *waiting_pane == pane
                    )
                });
            }

            News::Said {
                pane,
                event: Event::CommandEnded { .. },
            } => {
                let pane = *pane;

                self.drop_oldest_beyond(MOST_COMMANDS_PER_PANE - 1, |waiting| {
                    matches!(
                        waiting,
                        News::Said {
                            pane: waiting_pane,
                            event: Event::CommandEnded { .. },
                        } if *waiting_pane == pane
                    )
                });
            }

            News::Told(_) => {
                self.drop_oldest_beyond(MOST_TOLD - 1, |waiting| matches!(waiting, News::Told(_)));
            }

            _ => {}
        }

        self.items.push_back(news);
    }

    pub fn pop(&mut self) -> Option<News> {
        self.items.pop_front()
    }

    pub fn take_all(&mut self) -> Vec<News> {
        self.items.drain(..).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    fn drop_oldest_beyond(&mut self, keep: usize, matches: impl Fn(&News) -> bool) {
        let mut count = self.items.iter().filter(|item| matches(item)).count();

        while count > keep {
            let Some(oldest) = self.items.iter().position(&matches) else {
                break;
            };

            self.items.remove(oldest);
            count -= 1;
        }
    }
}

fn is_same_singleton(waiting: &News, incoming: &News) -> bool {
    match (waiting, incoming) {
        (
            News::Said {
                pane: a,
                event: Event::Titled(_),
            },
            News::Said {
                pane: b,
                event: Event::Titled(_),
            },
        )
        | (
            News::Said {
                pane: a,
                event: Event::Rang,
            },
            News::Said {
                pane: b,
                event: Event::Rang,
            },
        )
        | (
            News::Said {
                pane: a,
                event: Event::Progressed(_),
            },
            News::Said {
                pane: b,
                event: Event::Progressed(_),
            },
        )
        | (
            News::Said {
                pane: a,
                event: Event::StatusChanged(_),
            },
            News::Said {
                pane: b,
                event: Event::StatusChanged(_),
            },
        )
        | (
            News::Said {
                pane: a,
                event: Event::Pointed(_),
            },
            News::Said {
                pane: b,
                event: Event::Pointed(_),
            },
        )
        | (News::HidesInput(a), News::HidesInput(b))
        | (News::Asks { pane: a, .. }, News::Asks { pane: b, .. })
        | (News::IsOn { pane: a, .. }, News::IsOn { pane: b, .. })
        | (News::FolderChanged { pane: a }, News::FolderChanged { pane: b })
        | (News::FolderFound { pane: a }, News::FolderFound { pane: b })
        | (News::Found { pane: a, .. }, News::Found { pane: b, .. }) => a == b,

        (
            News::Said {
                pane: a,
                event: Event::Copied { to: to_a, .. },
            },
            News::Said {
                pane: b,
                event: Event::Copied { to: to_b, .. },
            },
        ) => a == b && to_a == to_b,

        (News::HasChanged, News::HasChanged)
        | (News::IsDark(_), News::IsDark(_))
        | (News::IsStill(_), News::IsStill(_))
        | (News::IsReadAloud(_), News::IsReadAloud(_)) => true,

        _ => false,
    }
}

#[derive(Default)]
struct MailboxState {
    queue: Queue,
    is_closed: bool,
}

#[derive(Default)]
struct Mailbox {
    state: Mutex<MailboxState>,
    ready: Condvar,
}

#[derive(Clone)]
pub struct Herald {
    mailbox: Arc<Mailbox>,
    waker: Option<Waker>,
}

impl std::fmt::Debug for Herald {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Herald").finish_non_exhaustive()
    }
}

pub struct Heard {
    mailbox: Arc<Mailbox>,
}

impl Herald {
    pub fn to(waker: Waker) -> (Self, Heard) {
        let mailbox = Arc::new(Mailbox::default());

        (
            Self {
                mailbox: Arc::clone(&mailbox),
                waker: Some(waker),
            },
            Heard { mailbox },
        )
    }

    #[cfg(test)]
    pub fn silent() -> (Self, Heard) {
        let mailbox = Arc::new(Mailbox::default());

        (
            Self {
                mailbox: Arc::clone(&mailbox),
                waker: None,
            },
            Heard { mailbox },
        )
    }

    pub fn tell(&self, news: News) {
        let wake = {
            let mut state = self.mailbox.state.lock();

            if state.is_closed {
                return;
            }

            let was_empty = state.queue.is_empty();

            state.queue.push(news);
            self.mailbox.ready.notify_one();
            was_empty
        };

        if wake && let Some(waker) = &self.waker {
            waker.wake();
        }
    }

    pub fn tell_many(&self, batch: impl IntoIterator<Item = News>) {
        let wake = {
            let mut state = self.mailbox.state.lock();

            if state.is_closed {
                return;
            }

            let was_empty = state.queue.is_empty();

            for news in batch {
                state.queue.push(news);
            }

            let has_news = !state.queue.is_empty();

            if has_news {
                self.mailbox.ready.notify_one();
            }

            was_empty && has_news
        };

        if wake && let Some(waker) = &self.waker {
            waker.wake();
        }
    }
}

impl Heard {
    pub fn try_recv(&self) -> Option<News> {
        self.mailbox.state.lock().queue.pop()
    }

    pub fn take_all(&self) -> Vec<News> {
        self.mailbox.state.lock().queue.take_all()
    }

    #[cfg(test)]
    pub fn recv_timeout(&self, within: Duration) -> Option<News> {
        let deadline = Instant::now() + within;
        let mut state = self.mailbox.state.lock();

        loop {
            if let Some(news) = state.queue.pop() {
                return Some(news);
            }

            if self
                .mailbox
                .ready
                .wait_until(&mut state, deadline)
                .timed_out()
            {
                return state.queue.pop();
            }
        }
    }
}

impl Drop for Heard {
    fn drop(&mut self) {
        let mut state = self.mailbox.state.lock();

        state.is_closed = true;
        state.queue.clear();
    }
}

#[cfg(test)]
mod tests {
    use vibeterm_core::NamedPointer;
    use vibeterm_ui::{Host, PaneId};
    use vibeterm_vt::{Clipboard, Doing, Event, Notification, Progress, Status};

    use super::{Asked, Herald, MOST_NOTICES_PER_PANE, News};

    fn notice(id: Option<&str>, title: &str) -> Event {
        Event::Notified(Notification {
            id: id.map(str::to_owned),
            title: title.to_owned(),
            ..Notification::default()
        })
    }

    #[test]
    fn progress_titles_bells_and_statuses_gather_to_the_last_per_pane() {
        let (herald, heard) = Herald::silent();
        let first = PaneId::another();
        let second = PaneId::another();

        for percent in 0..=100 {
            herald.tell(News::Said {
                pane: first,
                event: Event::Progressed(Progress::Percent(percent)),
            });
            herald.tell(News::Said {
                pane: first,
                event: Event::Titled(format!("step {percent}")),
            });
            herald.tell(News::Said {
                pane: first,
                event: Event::Rang,
            });
            herald.tell(News::Said {
                pane: first,
                event: Event::StatusChanged(Some(Status {
                    doing: Doing::Working,
                    needs: None,
                    progress: Some(percent),
                    app: None,
                    title: None,
                    message: None,
                })),
            });
            herald.tell(News::Said {
                pane: first,
                event: Event::Copied {
                    to: Clipboard::Clipboard,
                    text: format!("clip {percent}"),
                },
            });
            herald.tell(News::Said {
                pane: first,
                event: Event::Copied {
                    to: Clipboard::Primary,
                    text: format!("sel {percent}"),
                },
            });

            let shape = NamedPointer::ALL[usize::from(percent) % NamedPointer::ALL.len()];

            herald.tell(News::Said {
                pane: first,
                event: Event::Pointed(Some(shape)),
            });
        }

        herald.tell(News::Said {
            pane: second,
            event: Event::Progressed(Progress::Going),
        });

        let got = heard.take_all();

        assert_eq!(got.len(), 8);
        assert!(matches!(
            &got[0],
            News::Said {
                pane,
                event: Event::Progressed(Progress::Percent(100))
            } if *pane == first
        ));
        assert!(matches!(
            &got[1],
            News::Said {
                pane,
                event: Event::Titled(title)
            } if *pane == first && title == "step 100"
        ));
        assert!(matches!(
            &got[2],
            News::Said {
                pane,
                event: Event::Rang
            } if *pane == first
        ));
        assert!(matches!(
            &got[3],
            News::Said {
                pane,
                event: Event::StatusChanged(Some(status))
            } if *pane == first && status.progress == Some(100)
        ));
        assert!(matches!(
            &got[4],
            News::Said {
                pane,
                event: Event::Copied {
                    to: Clipboard::Clipboard,
                    text
                }
            } if *pane == first && text == "clip 100"
        ));
        assert!(matches!(
            &got[5],
            News::Said {
                pane,
                event: Event::Copied {
                    to: Clipboard::Primary,
                    text
                }
            } if *pane == first && text == "sel 100"
        ));

        let last_shape = NamedPointer::ALL[100 % NamedPointer::ALL.len()];

        assert!(matches!(
            &got[6],
            News::Said {
                pane,
                event: Event::Pointed(Some(shape))
            } if *pane == first && *shape == last_shape
        ));
        assert!(matches!(
            &got[7],
            News::Said {
                pane,
                event: Event::Progressed(Progress::Going)
            } if *pane == second
        ));
    }

    #[test]
    fn notices_replace_by_id_drop_oldest_beyond_the_bound_and_keep_order() {
        let (herald, heard) = Herald::silent();
        let pane = PaneId::another();

        herald.tell(News::Said {
            pane,
            event: notice(Some("a"), "first"),
        });
        herald.tell(News::Said {
            pane,
            event: notice(Some("b"), "second"),
        });
        herald.tell(News::Said {
            pane,
            event: notice(Some("a"), "updated"),
        });

        let titles: Vec<String> = heard
            .take_all()
            .into_iter()
            .filter_map(|news| match news {
                News::Said {
                    event: Event::Notified(notification),
                    ..
                } => Some(notification.title),
                _ => None,
            })
            .collect();

        assert_eq!(titles, ["updated", "second"]);

        for number in 0..(MOST_NOTICES_PER_PANE + 5) {
            herald.tell(News::Said {
                pane,
                event: notice(None, &format!("n{number}")),
            });
        }

        let kept: Vec<String> = heard
            .take_all()
            .into_iter()
            .filter_map(|news| match news {
                News::Said {
                    event: Event::Notified(notification),
                    ..
                } => Some(notification.title),
                _ => None,
            })
            .collect();
        let expected: Vec<String> = (5..(MOST_NOTICES_PER_PANE + 5))
            .map(|number| format!("n{number}"))
            .collect();

        assert_eq!(kept, expected);
    }

    #[test]
    fn closing_a_waiting_notice_removes_it_and_keeps_one_close() {
        let (herald, heard) = Herald::silent();
        let pane = PaneId::another();

        herald.tell(News::Said {
            pane,
            event: notice(Some("job"), "waiting"),
        });
        herald.tell(News::Said {
            pane,
            event: Event::NotificationClosed {
                id: "job".to_owned(),
            },
        });
        herald.tell(News::Said {
            pane,
            event: Event::NotificationClosed {
                id: "job".to_owned(),
            },
        });

        let got = heard.take_all();

        assert_eq!(got.len(), 1);
        assert!(matches!(
            &got[0],
            News::Said {
                pane: got_pane,
                event: Event::NotificationClosed { id }
            } if *got_pane == pane && id == "job"
        ));
    }

    #[test]
    fn prompts_and_hosts_gather_to_the_last_per_pane() {
        let (herald, heard) = Herald::silent();
        let pane = PaneId::another();

        for line in 0..100 {
            herald.tell(News::Asks {
                pane,
                asked: Some(Asked {
                    by: "sudo".to_owned(),
                    said: "password:".to_owned(),
                    line,
                }),
            });
            herald.tell(News::IsOn { pane, host: None });
        }

        herald.tell(News::Asks { pane, asked: None });

        let got = heard.take_all();

        assert_eq!(got.len(), 2);
        assert!(matches!(&got[0], News::Asks { asked: None, .. }));
        assert!(matches!(&got[1], News::IsOn { host: None, .. }));
    }

    #[test]
    fn ended_prompts_hosts_and_other_panes_survive_a_flood_in_order() {
        let (herald, heard) = Herald::silent();
        let flooding = PaneId::another();
        let calm = PaneId::another();
        let host = Host::of("prod", "prod").unwrap();
        let asked = Asked {
            by: "sudo".to_owned(),
            said: "password:".to_owned(),
            line: 1,
        };

        herald.tell(News::IsOn {
            pane: flooding,
            host: Some(host.clone()),
        });
        herald.tell(News::Asks {
            pane: flooding,
            asked: Some(asked.clone()),
        });

        for number in 0..1_000 {
            herald.tell(News::Said {
                pane: flooding,
                event: notice(None, &format!("spam-{number}")),
            });

            if number == 500 {
                herald.tell(News::Said {
                    pane: calm,
                    event: notice(Some("ok"), "calm notice"),
                });
            }
        }

        herald.tell(News::Ended {
            pane: flooding,
            code: Some(0),
        });

        let got = heard.take_all();
        let flooding_notices = got
            .iter()
            .filter(|news| {
                matches!(
                    news,
                    News::Said {
                        pane,
                        event: Event::Notified(_)
                    } if *pane == flooding
                )
            })
            .count();

        assert_eq!(flooding_notices, MOST_NOTICES_PER_PANE);
        assert!(matches!(
            &got[0],
            News::IsOn {
                pane,
                host: Some(got_host)
            } if *pane == flooding && *got_host == host
        ));
        assert!(matches!(
            &got[1],
            News::Asks {
                pane,
                asked: Some(got_asked)
            } if *pane == flooding && *got_asked == asked
        ));
        assert!(matches!(
            &got[2],
            News::Said {
                pane,
                event: Event::Notified(notification)
            } if *pane == calm && notification.title == "calm notice"
        ));
        assert!(matches!(
            got.last(),
            Some(News::Ended {
                pane,
                code: Some(0)
            }) if *pane == flooding
        ));
    }
}
