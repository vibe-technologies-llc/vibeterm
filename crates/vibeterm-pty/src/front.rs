use std::{
    ffi::{OsStr, OsString},
    fs,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::PathBuf,
};

use rustix::{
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
    let task = format!("task/{}/children", process.as_raw_nonzero());
    let said = fs::read_to_string(process_file(process, &task)).ok()?;

    Some(
        said.split_whitespace()
            .filter_map(|child| child.parse().ok().and_then(Pid::from_raw))
            .collect(),
    )
}

pub fn process_file(process: Pid, file: &str) -> PathBuf {
    PathBuf::from(format!("/proc/{}/{file}", process.as_raw_nonzero()))
}
