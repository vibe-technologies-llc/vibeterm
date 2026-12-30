use std::{
    ffi::{OsStr, OsString},
    fs, io,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

use rustix::{
    io::Errno,
    process::{Pid, getpgid},
    termios::{LocalModes, tcgetattr, tcgetpgrp},
};

use crate::{Program, Session, is_sandboxed};

const MOST_LOOKED_AT: usize = 256;
const ASK_FOR_PASSWORDS: [&str; 6] = ["sudo", "sudo-rs", "su", "su-rs", "doas", "passwd"];
const LEAD_ELSEWHERE: [&str; 13] = [
    "ssh",
    "sftp",
    "mosh-client",
    "telnet",
    "docker",
    "podman",
    "kubectl",
    "nsenter",
    "machinectl",
    "lxc",
    "incus",
    "adb",
    "et",
];

const SHELLS: [&str; 10] = [
    "bash", "zsh", "fish", "sh", "dash", "ksh", "nu", "elvish", "xonsh", "tcsh",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InFront {
    process: Pid,
    pub name: String,
}

impl InFront {
    fn of(process: Pid) -> Option<Self> {
        let name = fs::read_to_string(process_file(process, "comm")).ok()?;

        Some(Self {
            process,
            name: name.trim_end().to_owned(),
        })
    }

    pub fn arguments(&self) -> Option<Vec<OsString>> {
        let said = fs::read(process_file(self.process, "cmdline")).ok()?;

        Some(
            said.strip_suffix(&[0])?
                .split(|byte| *byte == 0)
                .map(|argument| OsString::from_vec(argument.to_vec()))
                .collect(),
        )
    }

    pub fn is_typed_into(&self) -> bool {
        const TERMINALS: [&str; 2] = ["/dev/pts/", "/dev/tty"];

        fs::read_link(process_file(self.process, "fd/0")).map_or(true, |read| {
            let read = read.to_string_lossy();

            TERMINALS.iter().any(|terminal| read.starts_with(terminal))
        })
    }

    fn is_a_shell_at_its_prompt(&self) -> bool {
        const NAMES_ITS_SETUP: [&str; 2] = ["--rcfile", "--init-file"];

        let arguments = self.arguments().unwrap_or_default();
        let runs_a_script = arguments.windows(2).any(|pair| {
            let [before, argument] = pair else {
                return false;
            };

            argument == "-c"
                || !argument.as_encoded_bytes().starts_with(b"-")
                    && !NAMES_ITS_SETUP.iter().any(|setup| before == setup)
        });

        SHELLS.contains(&self.name.as_str()) && !runs_a_script
    }

    fn acts_as_root(&self) -> bool {
        const EFFECTIVE: usize = 1;

        fs::read_to_string(process_file(self.process, "status")).is_ok_and(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("Uid:"))
                .and_then(|users| users.split_whitespace().nth(EFFECTIVE))
                == Some("0")
        })
    }

    fn was_started_with(&self, name: &OsStr, value: &OsStr) -> bool {
        let said = fs::read(process_file(self.process, "environ")).unwrap_or_default();

        said.split(|byte| *byte == 0).any(|pair| {
            pair.strip_prefix(name.as_bytes())
                .and_then(|rest| rest.strip_prefix(b"="))
                == Some(value.as_bytes())
        })
    }
}

impl Session {
    pub fn group_in_front(&self) -> Option<i32> {
        tcgetpgrp(self.terminal())
            .ok()
            .map(|group| group.as_raw_nonzero().get())
    }

    pub fn all_in_front(&self) -> Vec<InFront> {
        self.pids_in_front()
            .into_iter()
            .filter_map(InFront::of)
            .collect()
    }

    fn pids_in_front(&self) -> Vec<Pid> {
        let group = tcgetpgrp(self.terminal()).ok().filter(|_| !is_sandboxed());
        let Some(group) = group else {
            return Vec::new();
        };
        let others = descended_from(vec![self.leader()])
            .into_iter()
            .filter(|process| *process != group && getpgid(Some(*process)) == Ok(group));

        [group].into_iter().chain(others).collect()
    }

    pub fn may_lead_elsewhere(&self) -> bool {
        is_sandboxed() || self.leads_elsewhere()
    }

    pub fn leads_elsewhere(&self) -> bool {
        self.led_by().is_some()
    }

    pub fn led_by(&self) -> Option<InFront> {
        let leads = |found: Vec<InFront>| {
            let mut leading = found
                .into_iter()
                .filter(|process| LEAD_ELSEWHERE.contains(&process.name.as_str()));

            let first = leading.next()?;

            if first.is_typed_into() {
                return Some(first);
            }

            Some(leading.find(InFront::is_typed_into).unwrap_or(first))
        };
        let in_front = self.all_in_front();

        let waits_at_a_prompt = in_front
            .first()
            .is_some_and(InFront::is_a_shell_at_its_prompt);

        let below = || {
            descended_from(self.pids_in_front())
                .into_iter()
                .filter_map(InFront::of)
                .collect::<Vec<InFront>>()
        };

        leads(in_front).or_else(|| {
            if waits_at_a_prompt {
                None
            } else {
                leads(below())
            }
        })
    }

    pub fn connection(&self) -> Option<Vec<OsString>> {
        self.all_in_front()
            .iter()
            .find(|process| process.name == "ssh")?
            .arguments()
            .filter(|said| !said.iter().any(|argument| argument == "-s"))
    }

    pub fn has_a_shell_in_front(&self) -> bool {
        self.in_front()
            .is_some_and(|process| SHELLS.contains(&process.name.as_str()))
    }

    pub fn is_still(&self, program: &Program) -> bool {
        self.in_front().is_some_and(|process| {
            process.process == self.leader()
                && process
                    .arguments()
                    .is_some_and(|said| said.get(1..) == Some(program.args.as_slice()))
                && program
                    .environment
                    .iter()
                    .all(|(name, value)| process.was_started_with(name, value))
        })
    }

    fn in_front(&self) -> Option<InFront> {
        InFront::of(tcgetpgrp(self.terminal()).ok()?)
    }

    pub fn takes_whole_lines(&self) -> bool {
        tcgetattr(self.terminal()).is_ok_and(|modes| modes.local_modes.contains(LocalModes::ICANON))
    }

    pub fn hides_what_is_typed(&self) -> bool {
        tcgetattr(self.terminal()).is_ok_and(|modes| {
            !modes.local_modes.contains(LocalModes::ECHO)
                && modes.local_modes.contains(LocalModes::ISIG)
        })
    }

    pub fn who_may_ask_for_a_password(&self) -> Option<String> {
        self.all_in_front()
            .into_iter()
            .find(|process| {
                ASK_FOR_PASSWORDS.contains(&process.name.as_str())
                    && process.acts_as_root()
                    && children_of(process.process).is_some_and(|children| children.is_empty())
            })
            .map(|process| process.name)
    }
}

fn descended_from(mut found: Vec<Pid>) -> Vec<Pid> {
    let mut next = 0;

    while let Some(process) = found.get(next) {
        for child in children_of(*process).unwrap_or_default() {
            if found.len() < MOST_LOOKED_AT && !found.contains(&child) {
                found.push(child);
            }
        }

        next += 1;
    }

    found
}

fn children_of(process: Pid) -> Option<Vec<Pid>> {
    children_under(&process_file(process, "task"))
}

fn children_under(tasks: &Path) -> Option<Vec<Pid>> {
    let threads = fs::read_dir(tasks).ok()?;
    let mut children = Vec::new();
    let mut saw_a_thread = false;

    for thread in threads {
        let thread = match thread {
            Ok(thread) => thread,
            Err(error) if is_gone(&error) => continue,
            Err(_) => return None,
        };

        let said = match fs::read_to_string(thread.path().join("children")) {
            Ok(said) => said,
            Err(error) if is_gone(&error) => continue,
            Err(_) => return None,
        };

        saw_a_thread = true;

        for child in said
            .split_whitespace()
            .filter_map(|child| child.parse().ok().and_then(Pid::from_raw))
        {
            if !children.contains(&child) {
                children.push(child);
            }
        }
    }

    saw_a_thread.then_some(children)
}

fn is_gone(error: &io::Error) -> bool {
    error.kind() == io::ErrorKind::NotFound
        || error.raw_os_error() == Some(Errno::SRCH.raw_os_error())
}

pub fn process_file(process: Pid, file: &str) -> PathBuf {
    PathBuf::from(format!("/proc/{}/{file}", process.as_raw_nonzero()))
}

#[cfg(test)]
mod tests {
    use std::{
        env, fs,
        os::unix::fs::symlink,
        process::{self, Command},
        sync::mpsc::channel,
        thread,
        time::{Duration, Instant},
    };

    use rustix::process::{Pid, getpid};

    use super::{InFront, children_of, children_under, descended_from};

    #[test]
    fn a_child_started_by_another_thread_is_seen() {
        let folder = env::temp_dir().join(format!("vibeterm-thread-child-{}", process::id()));
        let far = folder.join("ssh");
        let (started, begun) = channel();
        let (end, ended) = channel();

        fs::create_dir_all(&folder).unwrap();
        symlink("/bin/sleep", &far).unwrap();

        let spawned = {
            let far = far.clone();

            thread::spawn(move || {
                let mut child = Command::new(&far).arg("30").spawn().unwrap();

                let pid = Pid::from_child(&child);

                started.send(pid).unwrap();

                let _ = ended.recv();
                let _ = child.kill();
                let _ = child.wait();
            })
        };

        let child = begun.recv().unwrap();
        let start = Instant::now();

        while InFront::of(child).is_none_or(|one| one.name != "ssh")
            && start.elapsed() < Duration::from_secs(5)
        {
            thread::sleep(Duration::from_millis(1));
        }

        let children = children_of(getpid());
        let below = descended_from(vec![getpid()]);
        let front = InFront::of(child);

        let _ = end.send(());

        spawned.join().unwrap();
        fs::remove_dir_all(&folder).unwrap();

        assert!(children.is_some_and(|children| children.contains(&child)));
        assert!(below.contains(&child));
        assert_eq!(front.map(|one| one.name).as_deref(), Some("ssh"));
    }

    #[test]
    fn children_are_found_once_and_unreadable_threads_are_not_taken_for_empty() {
        let tasks = env::temp_dir().join(format!("vibeterm-tasks-{}", process::id()));
        let first = tasks.join("10");
        let second = tasks.join("11");
        let gone = tasks.join("12");
        let unreadable = tasks.join("13");

        fs::create_dir_all(&first).unwrap();
        fs::create_dir_all(&second).unwrap();
        fs::create_dir_all(&gone).unwrap();
        fs::write(first.join("children"), "100 200\n").unwrap();
        fs::write(second.join("children"), "200 300\n").unwrap();

        let mut found = children_under(&tasks).unwrap();

        found.sort_by_key(|pid| pid.as_raw_nonzero().get());

        assert_eq!(
            found,
            [100, 200, 300]
                .into_iter()
                .filter_map(Pid::from_raw)
                .collect::<Vec<_>>()
        );

        fs::create_dir_all(unreadable.join("children")).unwrap();

        assert_eq!(children_under(&tasks), None);

        fs::remove_dir_all(&first).unwrap();
        fs::remove_dir_all(&second).unwrap();
        fs::remove_dir_all(&unreadable).unwrap();

        assert_eq!(children_under(&tasks), None);

        fs::remove_dir_all(&tasks).unwrap();
    }
}
