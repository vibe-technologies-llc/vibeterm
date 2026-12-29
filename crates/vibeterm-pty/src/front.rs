use std::{ffi::OsString, fs, os::unix::ffi::OsStringExt, path::PathBuf};

use rustix::{
    process::{Pid, getpgid},
    termios::{LocalModes, tcgetattr, tcgetpgrp},
};

use crate::{Session, is_sandboxed};

const MOST_LOOKED_AT: usize = 64;
const ASK_FOR_PASSWORDS: [&str; 6] = ["sudo", "sudo-rs", "su", "su-rs", "doas", "passwd"];
const LEAD_ELSEWHERE: [&str; 12] = [
    "ssh",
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

    fn children(&self) -> Option<Vec<Pid>> {
        let process = self.process.as_raw_nonzero();
        let said = fs::read_to_string(process_file(
            self.process,
            &format!("task/{process}/children"),
        ))
        .ok()?;

        Some(
            said.split_whitespace()
                .filter_map(|child| child.parse().ok().and_then(Pid::from_raw))
                .collect(),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellInFront {
    pub name: String,
    pub is_the_first: bool,
}

impl Session {
    pub fn group_in_front(&self) -> Option<i32> {
        tcgetpgrp(self.terminal())
            .ok()
            .map(|group| group.as_raw_nonzero().get())
    }

    pub fn all_in_front(&self) -> Vec<InFront> {
        self.found_in_front(|child, group| getpgid(Some(child)) == Ok(group))
    }

    fn found_in_front(&self, is_followed: impl Fn(Pid, Pid) -> bool) -> Vec<InFront> {
        let group = tcgetpgrp(self.terminal()).ok().filter(|_| !is_sandboxed());
        let Some(group) = group else {
            return Vec::new();
        };
        let mut found: Vec<InFront> = InFront::of(group).into_iter().collect();
        let mut next = 0;

        while let Some(process) = found.get(next) {
            let children = process.children().unwrap_or_default();
            let left = MOST_LOOKED_AT.saturating_sub(found.len());

            found.extend(
                children
                    .into_iter()
                    .filter(|child| is_followed(*child, group))
                    .filter_map(InFront::of)
                    .take(left),
            );
            next += 1;
        }

        found
    }

    pub fn may_lead_elsewhere(&self) -> bool {
        is_sandboxed() || self.leads_elsewhere()
    }

    pub fn leads_elsewhere(&self) -> bool {
        let is_led = |found: &[InFront]| {
            found
                .iter()
                .any(|process| LEAD_ELSEWHERE.contains(&process.name.as_str()))
        };
        let in_front = self.all_in_front();

        let waits_at_a_prompt = in_front
            .first()
            .is_some_and(InFront::is_a_shell_at_its_prompt);

        is_led(&in_front) || !waits_at_a_prompt && is_led(&self.found_in_front(|_, _| true))
    }

    pub fn connection(&self) -> Option<Vec<OsString>> {
        self.all_in_front()
            .iter()
            .find(|process| process.name == "ssh")?
            .arguments()
    }

    pub fn shell_in_front(&self) -> Option<ShellInFront> {
        let group = tcgetpgrp(self.terminal()).ok()?;
        let InFront { name, .. } = InFront::of(group)?;

        SHELLS.contains(&name.as_str()).then(|| ShellInFront {
            name,
            is_the_first: group == self.leader(),
        })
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
                    && process
                        .children()
                        .is_some_and(|children| children.is_empty())
            })
            .map(|process| process.name)
    }
}

pub fn process_file(process: Pid, file: &str) -> PathBuf {
    PathBuf::from(format!("/proc/{}/{file}", process.as_raw_nonzero()))
}
