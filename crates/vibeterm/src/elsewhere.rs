use std::ffi::OsString;

use vibeterm_ui::Host;

const OF_A_CONTAINER: Guide = Guide {
    verbs: &["exec", "attach"],
    letters: "euw",
    words: &[
        "--env",
        "--env-file",
        "--user",
        "--workdir",
        "--detach-keys",
    ],
};
const OF_LXD: Guide = Guide {
    verbs: &["exec", "shell", "console"],
    letters: "",
    words: &["--env", "--user", "--group", "--cwd", "--mode", "--project"],
};

struct Guide {
    verbs: &'static [&'static str],
    letters: &'static str,
    words: &'static [&'static str],
}

impl Guide {
    fn of(program: &str) -> Option<Self> {
        let straight_to = |letters| Self {
            verbs: &[],
            letters,
            words: &[],
        };

        Some(match program {
            "ssh" => straight_to("BbcDEeFIiJLlmOoPpQRSWw"),
            "sftp" => straight_to("BbcDFiJloPRSsX"),
            "mosh-client" => straight_to("p"),
            "et" => straight_to("cprtuk"),
            "telnet" => straight_to("belnXSk"),
            "docker" | "podman" => OF_A_CONTAINER,
            "lxc" | "incus" => OF_LXD,

            "kubectl" => Self {
                verbs: &["exec", "attach"],
                letters: "ncf",
                words: &[
                    "--namespace",
                    "--container",
                    "--filename",
                    "--context",
                    "--cluster",
                    "--kubeconfig",
                ],
            },

            "machinectl" => Self {
                verbs: &["shell", "login"],
                letters: "EMH",
                words: &["--uid", "--setenv", "--machine", "--host"],
            },

            _ => return None,
        })
    }

    fn led_to<'a>(&self, arguments: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
        let mut left = arguments.into_iter();
        let mut has_its_verb = self.verbs.is_empty();

        while let Some(argument) = left.next() {
            if argument.starts_with("--") {
                if self.words.contains(&argument) {
                    left.next();
                }

                continue;
            }

            if let Some(letters) = argument.strip_prefix('-') {
                let takes_a_value = letters.find(|letter| self.letters.contains(letter));

                if takes_a_value.is_some_and(|place| place + 1 == letters.len()) {
                    left.next();
                }

                continue;
            }

            if has_its_verb {
                return Some(argument);
            }

            if !self.verbs.contains(&argument) {
                return None;
            }

            has_its_verb = true;
        }

        None
    }
}

pub fn host_in(program: &str, arguments: &[OsString]) -> Option<Host> {
    let guide = Guide::of(program)?;
    let said: Vec<&str> = arguments
        .iter()
        .skip(1)
        .map_while(|argument| argument.to_str())
        .collect();

    let led_to = match said.first() {
        Some(asked) if program == "mosh-client" => {
            let asked = asked.strip_prefix("-# ")?.trim_end_matches('|');

            guide.led_to(asked.split_whitespace())
        }

        _ if program == "sftp" => guide.led_to(said).map(without_its_path),
        _ => guide.led_to(said),
    }?;
    let whole = led_to
        .strip_prefix("ssh://")
        .unwrap_or(led_to)
        .trim_end_matches('/');
    let place = whole.rsplit_once('@').map_or(whole, |(_, place)| place);

    Host::of(without_its_port(place), whole)
}

fn without_its_path(place: &str) -> &str {
    if let Some(address) = place.strip_prefix("sftp://") {
        return address.split('/').next().unwrap_or(address);
    }

    let after = place.find(']').unwrap_or(0);

    place[after..]
        .find(':')
        .map_or(place, |end| &place[..after + end])
}

fn without_its_port(place: &str) -> &str {
    if let Some((host, _)) = place
        .strip_prefix('[')
        .and_then(|place| place.split_once(']'))
    {
        return host;
    }

    match place.split_once(':') {
        Some((host, port)) if port.bytes().all(|letter| letter.is_ascii_digit()) => host,
        _ => place,
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use super::host_in;

    fn led_to(arguments: &[&str]) -> Option<String> {
        let words: Vec<OsString> = arguments.iter().map(OsString::from).collect();

        host_in(arguments[0], &words).map(|host| host.name)
    }

    fn by_words(line: &str) -> Option<String> {
        led_to(&line.split(' ').collect::<Vec<&str>>())
    }

    #[test]
    fn the_host_is_found_among_the_options_of_what_leads_there() {
        for (line, wanted) in [
            ("ssh box", "box"),
            (
                "ssh -vp2222 -i /key -L 80:a:80 -A me@box.lan ls -la",
                "box.lan",
            ),
            ("ssh -l me -J hop -- box", "box"),
            ("ssh ssh://me@box:2222/", "box"),
            ("ssh fe80::1", "fe80::1"),
            ("ssh ssh://[fe80::1]:22", "fe80::1"),
            ("et -p 2022 me@box:2022", "box"),
            ("sftp -P 2222 me@box:/srv", "box"),
            ("sftp -- box:src", "box"),
            ("sftp sftp://me@box:2222/srv/a", "box"),
            ("sftp me@[fe80::1]:a:b", "fe80::1"),
            ("docker exec -it -u root web bash", "web"),
            ("podman --log-level=debug exec -ite A=1 db sh", "db"),
            ("kubectl -n prod exec -it pod-1 -c app -- sh", "pod-1"),
            ("machinectl shell me@fedora", "fedora"),
            ("incus exec c1 -- bash", "c1"),
        ] {
            assert_eq!(by_words(line).as_deref(), Some(wanted), "{line}");
        }

        assert_eq!(
            led_to(&["mosh-client", "-# -p 60001 me@box |", "10.0.0.7", "60001"]).as_deref(),
            Some("box")
        );
    }

    #[test]
    fn what_goes_nowhere_names_no_host() {
        for line in [
            "ssh -V",
            "docker compose up",
            "docker ps",
            "kubectl get pods",
            "adb shell",
            "vim box",
        ] {
            assert_eq!(by_words(line), None, "{line}");
        }
    }
}
