use std::{
    fs,
    sync::{Arc, Once, atomic::AtomicBool},
};

use signal_hook::{
    consts::{
        SIGCHLD, SIGCONT, SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP, SIGTTIN, SIGTTOU, SIGWINCH,
    },
    flag,
};

const TOLD: [i32; 10] = [
    SIGCHLD, SIGCONT, SIGHUP, SIGINT, SIGQUIT, SIGTERM, SIGTSTP, SIGTTIN, SIGTTOU, SIGWINCH,
];

pub fn give_none_ignored() {
    static ONCE: Once = Once::new();

    ONCE.call_once(|| {
        let ignored = fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|status| ignored_in(&status))
            .unwrap_or(0);

        for signal in TOLD {
            if ignored >> (signal - 1) & 1 == 1
                && let Err(error) = flag::register(signal, Arc::new(AtomicBool::new(false)))
            {
                tracing::debug!(
                    signal,
                    error = &error as &dyn std::error::Error,
                    "a child will ignore a signal"
                );
            }
        }
    });
}

fn ignored_in(status: &str) -> Option<u64> {
    let mask = status
        .lines()
        .find_map(|line| line.strip_prefix("SigIgn:"))?;

    u64::from_str_radix(mask.trim(), 16).ok()
}

#[cfg(test)]
mod tests {
    use super::ignored_in;

    #[test]
    fn the_signals_ignored_are_read_out_of_the_kernels_status() {
        let status = "Name:\tsh\nSigIgn:\t0000000000000006\nSigCgt:\t0000000000010000\n";

        assert_eq!(ignored_in(status), Some(6));
        assert_eq!(ignored_in("Name:\tsh\n"), None);
    }
}
