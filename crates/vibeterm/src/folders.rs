use std::{
    collections::{HashMap, VecDeque},
    mem,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use parking_lot::{Condvar, Mutex};
use vibeterm_ui::PaneId;

use crate::{
    news::{Herald, News},
    shell::Shell,
};

pub const FOLDER_WAIT: Duration = Duration::from_millis(60);
const MOST_IDLE_WORKERS: usize = 2;
const IDLE_FOR: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnownFolder {
    pub folder: Option<PathBuf>,
    pub here: Option<PathBuf>,
}

struct Target {
    shell: Arc<Shell>,
    host: String,
}

struct Entry<T> {
    started: Option<Instant>,
    again: Option<T>,
    waiters: Vec<u64>,
}

impl<T> Default for Entry<T> {
    fn default() -> Self {
        Self {
            started: None,
            again: None,
            waiters: Vec::new(),
        }
    }
}

struct State<T> {
    panes: HashMap<PaneId, Entry<T>>,
    queued: VecDeque<(PaneId, T)>,
    idle_workers: usize,
    is_closed: bool,
}

impl<T> Default for State<T> {
    fn default() -> Self {
        Self {
            panes: HashMap::new(),
            queued: VecDeque::new(),
            idle_workers: 0,
            is_closed: false,
        }
    }
}

struct Shared<T, L, A> {
    state: Mutex<State<T>>,
    ready: Condvar,
    herald: Herald,
    lookup: L,
    apply: A,
}

struct FoldersCore<T, L, A>
where
    T: Send + 'static,
    L: Fn(&T) -> KnownFolder + Send + Sync + 'static,
    A: Fn(&T, KnownFolder) -> bool + Send + Sync + 'static,
{
    shared: Arc<Shared<T, L, A>>,
}

impl<T, L, A> FoldersCore<T, L, A>
where
    T: Send + 'static,
    L: Fn(&T) -> KnownFolder + Send + Sync + 'static,
    A: Fn(&T, KnownFolder) -> bool + Send + Sync + 'static,
{
    fn with(herald: Herald, lookup: L, apply: A) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::default(),
                ready: Condvar::new(),
                herald,
                lookup,
                apply,
            }),
        }
    }

    fn ask(&self, pane: PaneId, target: T) {
        let mut state = self.shared.state.lock();

        if state.is_closed {
            return;
        }

        let entry = state.panes.entry(pane).or_default();

        if entry.started.is_some() {
            entry.again = Some(target);
            return;
        }

        entry.started = Some(Instant::now());
        self.dispatch(&mut state, pane, target);
    }

    fn ask_for_open(&self, pane: PaneId, target: T, serial: u64) -> bool {
        let mut state = self.shared.state.lock();

        if state.is_closed {
            return false;
        }

        let entry = state.panes.entry(pane).or_default();

        if let Some(started) = entry.started {
            if started.elapsed() >= FOLDER_WAIT {
                return false;
            }

            entry.waiters.push(serial);
            return true;
        }

        entry.started = Some(Instant::now());
        entry.waiters.push(serial);
        self.dispatch(&mut state, pane, target);
        true
    }

    fn timed_out(&self, pane: PaneId, serial: u64) {
        let mut state = self.shared.state.lock();

        if let Some(entry) = state.panes.get_mut(&pane) {
            entry.waiters.retain(|waiting| *waiting != serial);
        }
    }

    fn forget(&self, pane: PaneId) {
        self.shared.state.lock().panes.remove(&pane);
    }

    fn dispatch(&self, state: &mut State<T>, pane: PaneId, target: T) {
        state.queued.push_back((pane, target));

        if state.idle_workers > 0 {
            self.shared.ready.notify_one();
            return;
        }

        let shared = Arc::clone(&self.shared);

        thread::spawn(move || work(shared));
    }
}

impl<T, L, A> Drop for FoldersCore<T, L, A>
where
    T: Send + 'static,
    L: Fn(&T) -> KnownFolder + Send + Sync + 'static,
    A: Fn(&T, KnownFolder) -> bool + Send + Sync + 'static,
{
    fn drop(&mut self) {
        let mut state = self.shared.state.lock();

        state.is_closed = true;
        state.queued.clear();
        self.shared.ready.notify_all();
    }
}

fn work<T, L, A>(shared: Arc<Shared<T, L, A>>)
where
    T: Send + 'static,
    L: Fn(&T) -> KnownFolder + Send + Sync + 'static,
    A: Fn(&T, KnownFolder) -> bool + Send + Sync + 'static,
{
    loop {
        let Some((pane, mut target)) = next_job(&shared) else {
            return;
        };

        loop {
            let known = (shared.lookup)(&target);

            let (waiters, next) = {
                let mut state = shared.state.lock();

                if state.is_closed {
                    return;
                }

                let Some(entry) = state.panes.get_mut(&pane) else {
                    break;
                };

                let waiters = mem::take(&mut entry.waiters);
                let next = entry.again.take();

                entry.started = next.is_some().then(Instant::now);
                (waiters, next)
            };

            let has_changed = (shared.apply)(&target, known.clone());

            if has_changed {
                shared.herald.tell(News::FolderFound { pane });
            }

            for serial in waiters {
                shared.herald.tell(News::FolderForOpen {
                    serial,
                    folder: known.folder.clone(),
                });
            }

            match next {
                Some(again) => target = again,
                None => break,
            }
        }
    }
}

fn next_job<T, L, A>(shared: &Shared<T, L, A>) -> Option<(PaneId, T)> {
    let mut state = shared.state.lock();

    loop {
        if let Some(job) = state.queued.pop_front() {
            return Some(job);
        }

        if state.is_closed || state.idle_workers >= MOST_IDLE_WORKERS {
            return None;
        }

        state.idle_workers += 1;

        let timed_out = shared.ready.wait_for(&mut state, IDLE_FOR).timed_out();

        state.idle_workers -= 1;

        if state.queued.is_empty() && (state.is_closed || timed_out) {
            return None;
        }
    }
}

type Lookup = fn(&Target) -> KnownFolder;
type Apply = fn(&Target, KnownFolder) -> bool;

pub struct Folders(FoldersCore<Target, Lookup, Apply>);

impl Folders {
    pub fn telling(herald: Herald) -> Self {
        Self(FoldersCore::with(
            herald,
            |target| target.shell.find_folder(&target.host),
            |target, known| target.shell.set_known_folder(known),
        ))
    }

    pub fn ask(&self, shell: Arc<Shell>, host: String) {
        let pane = shell.pane;

        self.0.ask(pane, Target { shell, host });
    }

    pub fn ask_for_open(&self, shell: Arc<Shell>, host: String, serial: u64) -> bool {
        let pane = shell.pane;

        self.0.ask_for_open(pane, Target { shell, host }, serial)
    }

    pub fn timed_out(&self, pane: PaneId, serial: u64) {
        self.0.timed_out(pane, serial);
    }

    pub fn forget(&self, pane: PaneId) {
        self.0.forget(pane);
    }
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        path::PathBuf,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
            mpsc::channel,
        },
        thread,
        time::Duration,
    };

    use parking_lot::Mutex;
    use vibeterm_ui::PaneId;

    use super::{FOLDER_WAIT, FoldersCore, KnownFolder};
    use crate::news::{Herald, News};

    const DEADLINE: Duration = Duration::from_secs(2);

    fn known(path: &str) -> KnownFolder {
        let path = PathBuf::from(path);

        KnownFolder {
            folder: Some(path.clone()),
            here: Some(path),
        }
    }

    #[test]
    fn repeated_asks_for_one_pane_gather_into_one_follow_up() {
        let (herald, heard) = Herald::silent();
        let pane = PaneId::another();
        let (started_tx, started_rx) = channel();
        let (release_tx, release_rx) = channel();
        let release_rx = Mutex::new(release_rx);
        let calls = Arc::new(AtomicUsize::new(0));
        let stored: Arc<Mutex<HashMap<PaneId, KnownFolder>>> = Arc::default();

        let calls_in = Arc::clone(&calls);
        let stored_in = Arc::clone(&stored);

        let folders = FoldersCore::with(
            herald,
            move |(pane, label): &(PaneId, String)| {
                let count = calls_in.fetch_add(1, Ordering::SeqCst);

                if count == 0 {
                    let _ = started_tx.send(*pane);
                    let _ = release_rx.lock().recv();
                }

                known(label)
            },
            move |(pane, _), folder| {
                let mut map = stored_in.lock();

                let changed = map.get(pane) != Some(&folder);

                map.insert(*pane, folder);
                changed
            },
        );

        folders.ask(pane, (pane, "/first".to_owned()));

        assert_eq!(started_rx.recv_timeout(DEADLINE), Ok(pane));

        for step in ["second", "third", "fourth", "last"] {
            folders.ask(pane, (pane, format!("/{step}")));
        }

        release_tx.send(()).unwrap();

        let first = heard.recv_timeout(DEADLINE);
        let second = heard.recv_timeout(DEADLINE);

        assert!(matches!(first, Some(News::FolderFound { pane: got }) if got == pane));
        assert!(matches!(second, Some(News::FolderFound { pane: got }) if got == pane));
        assert!(heard.recv_timeout(Duration::from_millis(50)).is_none());
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert_eq!(stored.lock().get(&pane), Some(&known("/last")));
    }

    #[test]
    fn a_hanging_folder_for_one_pane_never_holds_up_another_pane() {
        let (herald, heard) = Herald::silent();
        let stuck = PaneId::another();
        let healthy = PaneId::another();
        let (stuck_tx, stuck_rx) = channel();
        let (release_tx, release_rx) = channel();
        let release_rx = Mutex::new(release_rx);
        let stored: Arc<Mutex<HashMap<PaneId, KnownFolder>>> = Arc::default();

        let stored_in = Arc::clone(&stored);
        let folders = FoldersCore::with(
            herald,
            move |(pane, label): &(PaneId, String)| {
                if *pane == stuck {
                    let _ = stuck_tx.send(());
                    let _ = release_rx.lock().recv();
                }

                known(label)
            },
            move |(pane, _), folder| {
                let mut map = stored_in.lock();

                let changed = map.get(pane) != Some(&folder);

                map.insert(*pane, folder);
                changed
            },
        );

        folders.ask(stuck, (stuck, "/mnt/hung".to_owned()));

        assert_eq!(stuck_rx.recv_timeout(DEADLINE), Ok(()));

        folders.ask(healthy, (healthy, "/tmp/ok".to_owned()));

        assert!(matches!(
            heard.recv_timeout(DEADLINE),
            Some(News::FolderFound { pane }) if pane == healthy
        ));
        assert_eq!(stored.lock().get(&healthy), Some(&known("/tmp/ok")));
        assert_eq!(stored.lock().get(&stuck), None);

        let _ = release_tx.send(());

        assert!(matches!(
            heard.recv_timeout(DEADLINE),
            Some(News::FolderFound { pane }) if pane == stuck
        ));
        assert_eq!(stored.lock().get(&stuck), Some(&known("/mnt/hung")));
    }

    #[test]
    fn opening_from_a_stuck_pane_does_not_wait_and_a_timed_out_open_sends_no_late_reply() {
        let (herald, heard) = Herald::silent();
        let pane = PaneId::another();
        let (started_tx, started_rx) = channel();
        let (release_tx, release_rx) = channel();
        let release_rx = Mutex::new(release_rx);

        let folders = FoldersCore::with(
            herald,
            move |label: &String| {
                let _ = started_tx.send(());
                let _ = release_rx.lock().recv();
                known(label)
            },
            |_, _| true,
        );

        assert!(folders.ask_for_open(pane, "/mnt/hung".to_owned(), 1));
        assert_eq!(started_rx.recv_timeout(DEADLINE), Ok(()));

        thread::sleep(FOLDER_WAIT + Duration::from_millis(10));

        assert!(!folders.ask_for_open(pane, "/mnt/hung".to_owned(), 2));

        folders.timed_out(pane, 1);

        let _ = release_tx.send(());

        assert!(matches!(
            heard.recv_timeout(DEADLINE),
            Some(News::FolderFound { pane: got }) if got == pane
        ));
        assert!(heard.recv_timeout(Duration::from_millis(50)).is_none());
    }
}
