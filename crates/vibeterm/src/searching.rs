use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc::{Receiver, Sender, channel},
};

use parking_lot::MutexGuard;
use vibeterm_ui::PaneId;
use vibeterm_vt::{LineFound, SearchOptions, Searching, Terminal};

use crate::{
    crew,
    news::{Herald, News},
    shell::Shell,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Everywhere {
    pub serial: u64,
    pub count: usize,
    pub panes: usize,
    pub lines: Vec<(PaneId, LineFound)>,
}

struct AskAll {
    serial: u64,
    text: String,
    shells: Vec<Arc<Shell>>,
}

pub struct Wide {
    asks: Sender<AskAll>,
    latest: Arc<AtomicU64>,
}

impl Wide {
    pub fn telling(herald: Herald) -> Self {
        let (asks, wants) = channel::<AskAll>();
        let latest = Arc::new(AtomicU64::new(0));
        let seen = Arc::clone(&latest);

        crew::set_to(move || {
            while let Ok(first) = wants.recv() {
                let ask = wants.try_iter().last().unwrap_or(first);
                let is_wanted = || seen.load(Ordering::SeqCst) == ask.serial;

                if let Some(found) = found_everywhere(&ask, is_wanted) {
                    herald.tell(News::FoundEverywhere(Box::new(found)));
                }
            }
        });

        Self { asks, latest }
    }

    pub fn ask(&self, shells: Vec<Arc<Shell>>, text: String) -> u64 {
        let serial = self.latest.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.asks.send(AskAll {
            serial,
            text,
            shells,
        });

        serial
    }

    pub fn stop(&self) {
        self.latest.fetch_add(1, Ordering::SeqCst);
    }
}

impl Drop for Wide {
    fn drop(&mut self) {
        self.stop();
    }
}

fn found_everywhere(ask: &AskAll, is_wanted: impl Fn() -> bool) -> Option<Everywhere> {
    const MOST_OF_A_PANE: usize = 100;

    let mut found = Everywhere {
        serial: ask.serial,
        count: 0,
        panes: 0,
        lines: Vec::new(),
    };

    for shell in &ask.shells {
        let mut searching = Searching::new(&ask.text);

        loop {
            if !is_wanted() {
                return None;
            }

            let terminal = shell.terminal();

            if !terminal.search_a_piece(&mut searching) {
                let (count, lines) = terminal.lines_found(searching, MOST_OF_A_PANE);

                MutexGuard::unlock_fair(terminal);
                found.count += count;
                found.panes += usize::from(count > 0);
                found
                    .lines
                    .extend(lines.into_iter().map(|line| (shell.pane, line)));
                break;
            }

            MutexGuard::unlock_fair(terminal);
        }
    }

    Some(found)
}

struct Ask<T> {
    pane: PaneId,
    serial: u64,
    text: String,
    options: SearchOptions,
    target: T,
}

pub struct Searcher {
    asks: Sender<Ask<Arc<Shell>>>,
    latest: Arc<AtomicU64>,
}

impl Searcher {
    pub fn telling(herald: Herald) -> Self {
        let (asks, wants) = channel();
        let latest = Arc::new(AtomicU64::new(0));
        let seen = Arc::clone(&latest);

        crew::set_to(move || {
            search_loop(
                &wants,
                &seen,
                |shell: &Arc<Shell>| shell.terminal(),
                |terminal, searching| terminal.search_a_piece(searching),
                move |pane, serial, found| {
                    herald.tell(News::Found {
                        pane,
                        serial,
                        found,
                    });
                },
            );
        });

        Self { asks, latest }
    }

    pub fn ask(&self, shell: Arc<Shell>, text: String, options: SearchOptions) -> u64 {
        let serial = self.latest.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.asks.send(Ask {
            pane: shell.pane,
            serial,
            text,
            options,
            target: shell,
        });

        serial
    }

    pub fn stop(&self) {
        self.latest.fetch_add(1, Ordering::SeqCst);
    }
}

impl Drop for Searcher {
    fn drop(&mut self) {
        self.stop();
    }
}

fn search_loop<T>(
    wants: &Receiver<Ask<T>>,
    latest: &AtomicU64,
    lock: impl Fn(&T) -> MutexGuard<'_, Terminal>,
    step: impl Fn(&Terminal, &mut Searching) -> bool,
    tell: impl Fn(PaneId, u64, Option<usize>),
) {
    while let Ok(first) = wants.recv() {
        let ask = wants.try_iter().last().unwrap_or(first);

        if latest.load(Ordering::SeqCst) != ask.serial {
            continue;
        }

        let mut searching = Searching::with(&ask.text, ask.options);

        if !searching.is_valid() {
            let mut terminal = lock(&ask.target);
            let is_current = latest.load(Ordering::SeqCst) == ask.serial;

            if is_current {
                terminal.stop_searching();
            }

            MutexGuard::unlock_fair(terminal);

            if is_current {
                tell(ask.pane, ask.serial, None);
            }

            continue;
        }

        loop {
            if latest.load(Ordering::SeqCst) != ask.serial {
                break;
            }

            let mut terminal = lock(&ask.target);

            if latest.load(Ordering::SeqCst) != ask.serial {
                MutexGuard::unlock_fair(terminal);
                break;
            }

            if !step(&terminal, &mut searching) && !searching.has_unmatched_lines() {
                let done = (latest.load(Ordering::SeqCst) == ask.serial)
                    .then(|| terminal.take_matches(searching));

                MutexGuard::unlock_fair(terminal);

                if let Some(found) = done {
                    tell(ask.pane, ask.serial, Some(found));
                }

                break;
            }

            MutexGuard::unlock_fair(terminal);
            searching.match_lines(|| latest.load(Ordering::SeqCst) == ask.serial);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        num::{NonZeroU16, NonZeroU32},
        sync::{
            Arc,
            atomic::{AtomicU64, AtomicUsize, Ordering},
            mpsc::channel,
        },
        thread,
    };

    use parking_lot::Mutex;
    use vibeterm_core::{CellSize, GridSize};
    use vibeterm_ui::PaneId;
    use vibeterm_vt::{Colours, CursorShape, SearchOptions, Settings, Terminal};

    use super::{Ask, search_loop};

    fn terminal_with(text: &str) -> Arc<Mutex<Terminal>> {
        let mut terminal = Terminal::new(
            Settings {
                size: GridSize {
                    columns: NonZeroU16::new(8).unwrap(),
                    rows: NonZeroU16::new(4).unwrap(),
                },
                cell: CellSize {
                    width: NonZeroU32::new(10).unwrap(),
                    height: NonZeroU32::new(20).unwrap(),
                },
                scrollback_lines: 200,
                cursor: CursorShape::Block,
                cursor_blinks: false,
            },
            Colours::default(),
        );

        let mut rest = text.as_bytes();

        while !rest.is_empty() {
            let read = terminal.read(rest);

            rest = &rest[read.length..];
        }

        Arc::new(Mutex::new(terminal))
    }

    #[test]
    fn an_older_search_gives_way_to_a_newer_one() {
        let pane = PaneId::another();
        let terminal = terminal_with("alpha\r\nbeta\r\nbeta\r\nalpha");
        let latest = Arc::new(AtomicU64::new(0));
        let (asks, wants) = channel::<Ask<Arc<Mutex<Terminal>>>>();
        let (done, results) = channel();
        let seen = Arc::clone(&latest);

        let worker = thread::spawn(move || {
            search_loop(
                &wants,
                &seen,
                |terminal: &Arc<Mutex<Terminal>>| terminal.lock(),
                |terminal, searching| terminal.search_up_to(searching, 8),
                move |pane, serial, found| {
                    let _ = done.send((pane, serial, found));
                },
            );
        });

        let held = terminal.lock();

        let first = latest.fetch_add(1, Ordering::SeqCst) + 1;

        asks.send(Ask {
            pane,
            serial: first,
            text: "alpha".to_owned(),
            options: SearchOptions::default(),
            target: Arc::clone(&terminal),
        })
        .unwrap();

        let second = latest.fetch_add(1, Ordering::SeqCst) + 1;

        asks.send(Ask {
            pane,
            serial: second,
            text: "beta".to_owned(),
            options: SearchOptions::default(),
            target: Arc::clone(&terminal),
        })
        .unwrap();

        drop(held);
        drop(asks);
        worker.join().unwrap();

        let got: Vec<_> = results.iter().collect();

        assert_eq!(got, [(pane, second, Some(2))]);
        assert_eq!(terminal.lock().matches().len(), 2);
    }

    #[test]
    fn an_in_progress_search_stops_at_its_next_piece_when_a_newer_one_arrives() {
        let pane = PaneId::another();
        let lines = format!("{}\r\nbeta\r\nbeta", "alpha\r\n".repeat(20));
        let terminal = terminal_with(&lines);
        let latest = Arc::new(AtomicU64::new(0));
        let pieces = Arc::new(AtomicUsize::new(0));
        let (asks, wants) = channel::<Ask<Arc<Mutex<Terminal>>>>();
        let (done, results) = channel();

        let first = latest.fetch_add(1, Ordering::SeqCst) + 1;

        asks.send(Ask {
            pane,
            serial: first,
            text: "alpha".to_owned(),
            options: SearchOptions::default(),
            target: Arc::clone(&terminal),
        })
        .unwrap();

        let second_asks = Mutex::new(Some(asks.clone()));
        let second_latest = Arc::clone(&latest);
        let second_terminal = Arc::clone(&terminal);
        let seen = Arc::clone(&latest);
        let counted = Arc::clone(&pieces);

        let worker = thread::spawn(move || {
            search_loop(
                &wants,
                &seen,
                |terminal: &Arc<Mutex<Terminal>>| terminal.lock(),
                move |terminal, searching| {
                    let more = terminal.search_up_to(searching, 8);

                    if counted.fetch_add(1, Ordering::SeqCst) == 0
                        && let Some(asks) = second_asks.lock().take()
                    {
                        let next = second_latest.fetch_add(1, Ordering::SeqCst) + 1;

                        let _ = asks.send(Ask {
                            pane,
                            serial: next,
                            text: "beta".to_owned(),
                            options: SearchOptions::default(),
                            target: Arc::clone(&second_terminal),
                        });
                    }

                    more
                },
                move |pane, serial, found| {
                    let _ = done.send((pane, serial, found));
                },
            );
        });

        drop(asks);
        worker.join().unwrap();

        let got: Vec<_> = results.iter().collect();

        assert_eq!(got, [(pane, first + 1, Some(2))]);
        assert_eq!(terminal.lock().matches().len(), 2);
        assert!(pieces.load(Ordering::SeqCst) < 25);
    }

    #[test]
    fn leaving_a_search_never_sets_matches_after_stop_searching() {
        let pane = PaneId::another();
        let terminal = terminal_with("needle\r\nneedle\r\nneedle");
        let latest = Arc::new(AtomicU64::new(0));
        let (asks, wants) = channel::<Ask<Arc<Mutex<Terminal>>>>();
        let (done, results) = channel();
        let seen = Arc::clone(&latest);

        let worker = thread::spawn(move || {
            search_loop(
                &wants,
                &seen,
                |terminal: &Arc<Mutex<Terminal>>| terminal.lock(),
                |terminal, searching| terminal.search_up_to(searching, 8),
                move |pane, serial, found| {
                    let _ = done.send((pane, serial, found));
                },
            );
        });

        let mut held = terminal.lock();
        let serial = latest.fetch_add(1, Ordering::SeqCst) + 1;

        asks.send(Ask {
            pane,
            serial,
            text: "needle".to_owned(),
            options: SearchOptions::default(),
            target: Arc::clone(&terminal),
        })
        .unwrap();

        latest.fetch_add(1, Ordering::SeqCst);
        held.stop_searching();
        drop(held);
        drop(asks);
        worker.join().unwrap();

        assert!(results.try_iter().next().is_none());
        assert!(terminal.lock().matches().is_empty());
    }

    #[test]
    fn a_pattern_is_matched_while_the_terminal_is_free() {
        let pane = PaneId::another();
        let terminal = terminal_with(&"a1\r\n".repeat(40));
        let latest = Arc::new(AtomicU64::new(1));
        let (asks, wants) = channel::<Ask<Arc<Mutex<Terminal>>>>();
        let (done, results) = channel();
        let seen = Arc::clone(&latest);

        asks.send(Ask {
            pane,
            serial: 1,
            text: r"[a-z]\d".to_owned(),
            options: SearchOptions {
                is_regex: true,
                ..SearchOptions::default()
            },
            target: Arc::clone(&terminal),
        })
        .unwrap();
        drop(asks);

        search_loop(
            &wants,
            &seen,
            |terminal: &Arc<Mutex<Terminal>>| terminal.lock(),
            |terminal, searching| {
                assert!(!searching.has_unmatched_lines());

                terminal.search_up_to(searching, 80)
            },
            move |pane, serial, found| {
                let _ = done.send((pane, serial, found));
            },
        );

        let got: Vec<_> = results.iter().collect();

        assert_eq!(got, [(pane, 1, Some(40))]);
        assert_eq!(terminal.lock().matches().len(), 40);
    }

    #[test]
    fn an_invalid_pattern_clears_matches_and_reports_none() {
        let pane = PaneId::another();
        let terminal = terminal_with("alpha\r\nbeta");
        let latest = Arc::new(AtomicU64::new(0));
        let (asks, wants) = channel::<Ask<Arc<Mutex<Terminal>>>>();
        let (done, results) = channel();
        let seen = Arc::clone(&latest);

        terminal.lock().search("alpha");

        assert_eq!(terminal.lock().matches().len(), 1);

        let worker = thread::spawn(move || {
            search_loop(
                &wants,
                &seen,
                |terminal: &Arc<Mutex<Terminal>>| terminal.lock(),
                |terminal, searching| terminal.search_up_to(searching, 8),
                move |pane, serial, found| {
                    let _ = done.send((pane, serial, found));
                },
            );
        });

        let serial = latest.fetch_add(1, Ordering::SeqCst) + 1;

        asks.send(Ask {
            pane,
            serial,
            text: "[unclosed".to_owned(),
            options: SearchOptions {
                is_regex: true,
                ..SearchOptions::default()
            },
            target: Arc::clone(&terminal),
        })
        .unwrap();

        drop(asks);
        worker.join().unwrap();

        let got: Vec<_> = results.iter().collect();

        assert_eq!(got, [(pane, serial, None)]);
        assert!(terminal.lock().matches().is_empty());
    }
}
