use std::{
    ffi::{OsStr, OsString},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use vibeterm_pty::{Program, is_sandboxed};
use vibeterm_ui::Host;

use crate::opening::on_the_path;

const SSH: &str = "ssh";
const ADDRESS: &str = "ssh://";
const LONGEST_NAME: usize = 253;
const LONGEST_USER: usize = 64;
const MOST_HOSTS: usize = 500;
const MOST_INCLUDED: usize = 4;
const LONGEST_FILE: u64 = 1 << 20;
const FLAGS_KEPT: &str = "46Cakx";
const FLAGS_LET_GO: &str = "AfgKMnqTtvXYy";
const TAKE_A_VALUE: &str = "BbcDEeFIiJLlmOoPpQRSWw";
const VALUES_KEPT: &str = "BbcFiJlmp";
const VALUES_LET_GO: &str = "DEeLPRSw";
const SETTINGS_KEPT: [&str; 14] = [
    "addressfamily",
    "compression",
    "connecttimeout",
    "hostkeyalias",
    "identitiesonly",
    "identityfile",
    "port",
    "preferredauthentications",
    "proxyjump",
    "pubkeyauthentication",
    "serveralivecountmax",
    "serveraliveinterval",
    "user",
    "userknownhostsfile",
];

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("`{host}` is not the name of a host")]
    HostUnusable { host: String },
    #[error("`{user}` is not the name of a user")]
    UserUnusable { user: String },
    #[error("`{port}` is not a port")]
    PortUnusable { port: String },
    #[error("the connection was made with `{option}`, which is not done again without being typed")]
    OptionLeftOut { option: String },
    #[error("this pane is not connected to another host by ssh")]
    NoConnection,
    #[error("ssh is not installed")]
    SshMissing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    user: Option<String>,
    host: String,
    port: Option<u16>,
    options: Vec<OsString>,
}

impl Connection {
    pub fn to(destination: &str) -> Result<Self, Refusal> {
        let is_an_address = destination
            .get(..ADDRESS.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(ADDRESS));
        let (is_an_address, said) = match destination.get(ADDRESS.len()..).filter(|_| is_an_address)
        {
            Some(rest) => (true, rest.split(['/', '?', '#']).next().unwrap_or(rest)),
            None => (false, destination),
        };
        let (user, place) = match said.rsplit_once('@') {
            Some((user, place)) => (Some(user), place),
            None => (None, said),
        };

        let (host, port) = if is_an_address {
            parted(place)
        } else {
            (place, None)
        };

        if !is_a_name(host, "._-:%") {
            return Err(Refusal::HostUnusable {
                host: host.to_owned(),
            });
        }

        if let Some(user) = user
            && !(is_a_name(user, "._-+") && user.len() <= LONGEST_USER)
        {
            return Err(Refusal::UserUnusable {
                user: user.to_owned(),
            });
        }

        let port = port
            .map(|port| {
                port.parse()
                    .ok()
                    .filter(|port| *port > 0)
                    .ok_or_else(|| Refusal::PortUnusable {
                        port: port.to_owned(),
                    })
            })
            .transpose()?;

        Ok(Self {
            user: user.map(str::to_owned),
            host: host.to_owned(),
            port,
            options: Vec::new(),
        })
    }

    pub fn as_started(arguments: &[OsString]) -> Result<Self, Refusal> {
        let mut options = Vec::new();
        let mut destination = None;
        let mut left = arguments.iter().skip(1);
        let mut takes_options = true;

        while let Some(argument) = left.next() {
            let said = argument.to_str().ok_or(Refusal::NoConnection)?;

            if takes_options && said == "--" {
                takes_options = false;
                continue;
            }

            let Some(letters) = said
                .strip_prefix('-')
                .filter(|letters| takes_options && !letters.is_empty())
            else {
                if destination.is_some() {
                    break;
                }

                destination = Some(said);
                continue;
            };

            options.extend(options_kept(letters, &mut left)?);
        }

        let connection = Self::to(destination.ok_or(Refusal::NoConnection)?)?;

        Ok(Self {
            options,
            ..connection
        })
    }

    pub fn host(&self) -> Option<Host> {
        Host::of(&self.host, &self.to_string())
    }

    pub fn spelled_out(&self) -> Vec<String> {
        const ON_A_LINE: usize = 56;

        let host: Vec<char> = self.host.chars().collect();
        let mut lines: Vec<String> = host
            .chunks(ON_A_LINE)
            .map(|part| part.iter().collect())
            .collect();

        lines.extend(self.user.iter().map(|user| format!("as {user}")));
        lines.extend(self.port.map(|port| format!("at port {port}")));
        lines
    }

    pub fn options_of_a_transfer(&self) -> Vec<OsString> {
        let mut args = Vec::new();
        let mut options = self.options.iter();

        while let Some(option) = options.next() {
            let letter = option.to_str().and_then(|option| option.strip_prefix('-'));
            let named = match letter {
                Some("4" | "6" | "C") => {
                    args.push(option.clone());
                    continue;
                }

                Some("c" | "F" | "i" | "J" | "o") => None,
                Some("b") => Some("BindAddress="),
                Some("B") => Some("BindInterface="),
                Some("l") => Some("User="),
                Some("m") => Some("MACs="),
                Some("p") => Some("Port="),
                _ => continue,
            };
            let value = options.next().cloned().unwrap_or_default();

            match named {
                None => args.extend([option.clone(), value]),

                Some(name) => {
                    let mut said = OsString::from(name);

                    said.push(value);
                    args.extend(["-o".into(), said]);
                }
            }
        }

        if let Some(port) = self.port {
            args.extend(["-o".into(), format!("Port={port}").into()]);
        }

        args
    }

    pub fn address_of_a_transfer(&self) -> String {
        let user = self.user.iter().map(|user| format!("{user}@"));
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };

        user.chain([host]).collect()
    }

    pub fn address_to_browse(&self, folder: Option<&str>) -> String {
        let port = self
            .port
            .map_or_else(String::new, |port| format!(":{port}"));
        let folder = folder
            .filter(|folder| folder.starts_with('/'))
            .unwrap_or_default();
        let mut path = String::new();

        for byte in folder.bytes() {
            if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
                path.push(char::from(byte));
            } else {
                path.push_str(&format!("%{byte:02X}"));
            }
        }

        format!("sftp://{}{port}{path}", self.address_of_a_transfer())
    }

    pub fn program(&self) -> Result<Program, Refusal> {
        let mut args: Vec<OsString> = vec!["-o".into(), "SendEnv=COLORTERM".into()];

        args.extend(self.options.iter().cloned());

        if let Some(port) = self.port {
            args.extend(["-p".into(), port.to_string().into()]);
        }

        args.extend(["--".into(), self.to_string().into()]);

        Ok(Program {
            path: if is_sandboxed() {
                SSH.into()
            } else {
                on_the_path(OsStr::new(SSH)).ok_or(Refusal::SshMissing)?
            },
            args,
            environment: Vec::new(),
        })
    }
}

impl std::fmt::Display for Connection {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(user) = &self.user {
            write!(formatter, "{user}@")?;
        }

        formatter.write_str(&self.host)
    }
}

fn options_kept<'a>(
    letters: &str,
    left: &mut impl Iterator<Item = &'a OsString>,
) -> Result<Vec<OsString>, Refusal> {
    let mut kept = Vec::new();

    for (place, letter) in letters.char_indices() {
        if !TAKE_A_VALUE.contains(letter) {
            if FLAGS_KEPT.contains(letter) {
                kept.push(format!("-{letter}").into());
            } else if !FLAGS_LET_GO.contains(letter) {
                return Err(Refusal::OptionLeftOut {
                    option: format!("-{letter}"),
                });
            }

            continue;
        }

        let beside = &letters[place + letter.len_utf8()..];
        let value: OsString = if beside.is_empty() {
            left.next().cloned().unwrap_or_default()
        } else {
            beside.into()
        };

        if letter == 'o' {
            let said = value.to_string_lossy();
            let name = said
                .split(['=', ' '])
                .next()
                .unwrap_or_default()
                .to_lowercase();

            if !SETTINGS_KEPT.contains(&name.as_str()) {
                return Err(Refusal::OptionLeftOut {
                    option: format!("-o {name}"),
                });
            }
        } else if VALUES_LET_GO.contains(letter) {
            break;
        } else if !VALUES_KEPT.contains(letter) {
            return Err(Refusal::OptionLeftOut {
                option: format!("-{letter}"),
            });
        }

        kept.extend([format!("-{letter}").into(), value]);
        break;
    }

    Ok(kept)
}

fn parted(place: &str) -> (&str, Option<&str>) {
    if let Some((host, rest)) = place
        .strip_prefix('[')
        .and_then(|place| place.split_once(']'))
    {
        return (host, rest.strip_prefix(':'));
    }

    match place.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (place, None),
    }
}

fn is_a_name(name: &str, marks: &str) -> bool {
    !name.is_empty()
        && name.len() <= LONGEST_NAME
        && name
            .starts_with(|first: char| first.is_ascii_alphanumeric() || matches!(first, '_' | ':'))
        && name
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || marks.contains(letter))
}

pub fn hosts_known(home: &Path) -> Vec<String> {
    let folder = home.join(".ssh");
    let mut hosts = Vec::new();

    read_hosts(&folder.join("config"), &folder, home, 0, &mut hosts);
    hosts
}

fn read_hosts(file: &Path, folder: &Path, home: &Path, depth: usize, hosts: &mut Vec<String>) {
    let mut text = String::new();

    let is_read = fs::metadata(file).is_ok_and(|said| said.is_file())
        && File::open(file)
            .is_ok_and(|file| file.take(LONGEST_FILE).read_to_string(&mut text).is_ok());

    if !is_read {
        return;
    }

    for line in text.lines() {
        let mut words = line
            .split(|letter: char| letter.is_whitespace() || matches!(letter, '=' | '"'))
            .filter(|word| !word.is_empty())
            .take_while(|word| !word.starts_with('#'));

        let Some(key) = words.next() else {
            continue;
        };

        if key.eq_ignore_ascii_case("host") {
            for name in words {
                let is_new = hosts.len() < MOST_HOSTS && !hosts.iter().any(|host| host == name);

                if is_new && Connection::to(name).is_ok() {
                    hosts.push(name.to_owned());
                }
            }
        } else if key.eq_ignore_ascii_case("include") && depth < MOST_INCLUDED {
            for included in words.flat_map(|pattern| matching(pattern, folder, home)) {
                read_hosts(&included, folder, home, depth + 1, hosts);
            }
        }
    }
}

fn matching(pattern: &str, folder: &Path, home: &Path) -> Vec<PathBuf> {
    let path = match pattern.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => folder.join(pattern),
    };
    let Some((before, after)) = path
        .file_name()
        .and_then(OsStr::to_str)
        .and_then(|name| name.split_once('*'))
    else {
        return vec![path];
    };

    let mut found: Vec<PathBuf> = path
        .parent()
        .and_then(|parent| fs::read_dir(parent).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| {
            let name = entry.file_name();

            name.to_str().is_some_and(|name| {
                name.len() >= before.len() + after.len()
                    && name.starts_with(before)
                    && name.ends_with(after)
                    && !name.starts_with('.')
            })
        })
        .map(|entry| entry.path())
        .take(MOST_HOSTS)
        .collect();

    found.sort_unstable();
    found
}

#[cfg(test)]
mod tests {
    use std::{env, ffi::OsString, fs, process};

    use super::{Connection, Refusal, hosts_known};

    fn started(line: &str) -> Result<Connection, Refusal> {
        let arguments: Vec<OsString> = line.split(' ').map(OsString::from).collect();

        Connection::as_started(&arguments)
    }

    fn again(line: &str) -> String {
        let connection = started(line).unwrap();
        let mut said: Vec<String> = connection
            .options
            .iter()
            .map(|option| option.to_string_lossy().into_owned())
            .collect();

        said.extend(connection.port.map(|port| port.to_string()));
        said.push(connection.to_string());
        said.join(" ")
    }

    #[test]
    fn an_address_that_could_say_more_than_a_host_is_refused() {
        for sly in [
            "ssh://-oProxyCommand=touch%20x/",
            "ssh://-oProxyCommand=x@host",
            "ssh://host;reboot",
            "ssh://$(reboot)",
            "ssh://`reboot`@host",
            "ssh://a b",
            "ssh://a\nb",
            "ssh://a%0ab;c",
            "ssh://",
            "ssh://user@",
            "ssh://user:secret@host",
            "ssh://host:0",
            "ssh://host:99999",
            "ssh://host:22x",
            "-oProxyCommand=x",
            "ho'st",
            "hōst",
        ] {
            assert!(Connection::to(sly).is_err(), "{sly:?}");
        }
    }

    #[test]
    fn a_host_is_browsed_by_an_address_that_says_only_a_place() {
        let connection = Connection::to("ssh://me@box:2222").unwrap();

        assert_eq!(
            connection.address_to_browse(Some("/srv/a b#c")),
            "sftp://me@box:2222/srv/a%20b%23c"
        );
        assert_eq!(
            connection.address_to_browse(Some("~/src")),
            "sftp://me@box:2222"
        );
    }

    #[test]
    fn a_host_is_connected_to_after_the_options_have_ended() {
        for (address, shown, port) in [
            (
                "ssh://me@example.org:2222/path",
                "me@example.org",
                Some(2222),
            ),
            ("ssh://[::1]:22", "::1", Some(22)),
            ("SSH://box", "box", None),
            ("me@fe80::1%eth0", "me@fe80::1%eth0", None),
        ] {
            let connection = Connection::to(address).unwrap();

            assert_eq!(
                (connection.to_string().as_str(), connection.port),
                (shown, port)
            );

            if let Ok(program) = connection.program() {
                let last: Vec<_> = program.args.iter().rev().take(2).collect();

                assert_eq!(last, [shown, "--"]);
                assert!(program.path.is_absolute());
            }
        }
    }

    #[test]
    fn the_host_is_told_first_and_whole_however_it_is_dressed_up() {
        let user = "github.com-aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        let dressed = Connection::to(&format!("ssh://{user}@evil.org:22")).unwrap();
        let host = format!("github.com.{}.evil.org", "a".repeat(200));
        let long = Connection::to(&host).unwrap().spelled_out();

        assert_eq!(
            dressed.spelled_out(),
            ["evil.org", &format!("as {user}"), "at port 22"]
        );
        assert_eq!(long.concat(), host);
        assert!(long.len() <= 6);
        assert!(Connection::to(&format!("ssh://{}@evil.org", "a".repeat(65))).is_err());
    }

    #[test]
    fn a_connection_is_made_again_without_what_it_carried() {
        assert_eq!(
            again("ssh -vp2222 -i /k -L 80:a:80 -A me@host ls -la"),
            "-p 2222 -i /k me@host"
        );
        assert_eq!(again("ssh host -l me -J hop"), "-l me -J hop host");
        assert_eq!(
            again("ssh -o Port=9 -oIdentitiesOnly=yes -- host"),
            "-o Port=9 -o IdentitiesOnly=yes host"
        );
    }

    #[test]
    fn a_connection_with_a_command_of_its_own_is_not_made_again_unasked() {
        for line in [
            "ssh -o ProxyCommand=evil host",
            "ssh -oLocalCommand=evil host",
            "ssh -o StrictHostKeyChecking=no host",
            "ssh -I /tmp/evil.so host",
            "ssh -N host",
            "ssh -W a:1 host",
        ] {
            assert!(
                matches!(started(line), Err(Refusal::OptionLeftOut { .. })),
                "{line}"
            );
        }

        assert_eq!(started("ssh -v"), Err(Refusal::NoConnection));
        assert!(started("ssh -- -oProxyCommand=evil").is_err());
    }

    #[test]
    fn hosts_are_read_with_what_is_included_and_never_a_pattern() {
        let home = env::temp_dir().join(format!("vibeterm-hosts-{}", process::id()));
        let more = home.join(".ssh/more");

        fs::create_dir_all(&more).unwrap();
        fs::write(
            home.join(".ssh/config"),
            "Include more/*.conf\nHost one two\n  HostName x\nHost *.org !three -evil a;b\nHost=four one # the old\nInclude config\n",
        )
        .unwrap();
        fs::write(more.join("a.conf"), "host five\n").unwrap();
        fs::write(more.join("a.txt"), "host six\n").unwrap();

        let hosts = hosts_known(&home);

        fs::remove_dir_all(&home).unwrap();

        assert_eq!(hosts, ["five", "one", "two", "four"]);
        assert!(hosts_known(&home).is_empty());
    }
}
