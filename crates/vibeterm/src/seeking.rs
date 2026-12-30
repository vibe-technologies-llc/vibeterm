use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    time::Instant,
};

use vibeterm_ui::PaneId;
use vibeterm_vt::{Found, LinkSeen, PathSeen};

use crate::{
    crew,
    house::Environment,
    layouts::Layout,
    news::{Herald, News},
    opening::{Spot, Way, file_in},
    remote::{Connection, hosts_known},
    shell::Shell,
    transfer::place_to_fetch,
};

const OPENED: [&str; 5] = ["https://", "http://", "mailto:", "ftp://", "git://"];
const CONNECTED: &str = "ssh://";
const NAMES_A_FILE: &str = "file://";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opens {
    Address,
    Host,
    Path(Spot),
    Nothing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    pub link: LinkSeen,
    pub opens: Opens,
}

pub enum Wanted {
    Under {
        shell: Arc<Shell>,
        host: String,
        found: Found,
    },
    Everything {
        shell: Arc<Shell>,
        host: String,
        found: Vec<Found>,
        copies: bool,
    },
    Way {
        spot: Spot,
        editor: Option<String>,
        environment: Option<Environment>,
    },
    Menu {
        shell: Arc<Shell>,
        host: String,
        found: Option<Found>,
        asked: Instant,
    },
    Hosts,
    Layouts(PathBuf),
    PlaceToFetch {
        connection: Connection,
        path: String,
        taken: Vec<PathBuf>,
        again: Option<PaneId>,
    },
}

#[derive(Debug)]
pub enum Sought {
    Under {
        pane: PaneId,
        thing: Option<Thing>,
    },
    Everything {
        pane: PaneId,
        things: Vec<Thing>,
        copies: bool,
    },
    Way {
        way: Way,
        name: OsString,
    },
    Menu {
        asked: Instant,
        thing: Option<Thing>,
        folder: Option<PathBuf>,
    },
    Hosts(Vec<String>),
    Layouts(Vec<Layout>),
    PlaceToFetch {
        connection: Connection,
        path: String,
        into: Option<PathBuf>,
        again: Option<PaneId>,
    },
}

pub struct Seeker(Sender<Wanted>);

impl Seeker {
    pub fn telling(herald: Herald) -> Self {
        let (wanted, wants) = channel();

        crew::set_to(move || seek(&wants, &herald));

        Self(wanted)
    }

    pub fn ask(&self, wanted: Wanted) {
        let _ = self.0.send(wanted);
    }
}

fn seek(wants: &Receiver<Wanted>, herald: &Herald) {
    while let Ok(first) = wants.recv() {
        let mut waiting: Vec<Wanted> = std::iter::once(first).chain(wants.try_iter()).collect();

        let last_under = waiting
            .iter()
            .rposition(|wanted| matches!(wanted, Wanted::Under { .. }));
        let mut place = 0;

        waiting.retain(|wanted| {
            place += 1;
            !matches!(wanted, Wanted::Under { .. }) || Some(place - 1) == last_under
        });

        for wanted in waiting {
            herald.tell(News::Sought(Box::new(sought(wanted))));
        }
    }
}

fn sought(wanted: Wanted) -> Sought {
    match wanted {
        Wanted::Under { shell, host, found } => Sought::Under {
            pane: shell.pane,
            thing: thing_in(found, shell.folder_here(&host).as_deref(), &host),
        },

        Wanted::Everything {
            shell,
            host,
            found,
            copies,
        } => {
            let folder = shell.folder_here(&host);
            let mut things: Vec<Thing> = Vec::new();

            for found in found.into_iter().rev() {
                if let Some(thing) = thing_in(found, folder.as_deref(), &host)
                    && !things.iter().any(|known| known.link.on == thing.link.on)
                {
                    things.push(thing);
                }
            }

            Sought::Everything {
                pane: shell.pane,
                things,
                copies,
            }
        }

        Wanted::Way {
            spot,
            editor,
            environment,
        } => Sought::Way {
            way: spot.way(editor.as_deref(), environment.as_deref()),
            name: spot.path.file_name().unwrap_or_default().to_owned(),
        },

        Wanted::Menu {
            shell,
            host,
            found,
            asked,
        } => {
            let folder = shell.folder_here(&host);

            Sought::Menu {
                asked,
                thing: found.and_then(|found| thing_in(found, folder.as_deref(), &host)),
                folder,
            }
        }

        Wanted::PlaceToFetch {
            connection,
            path,
            taken,
            again,
        } => Sought::PlaceToFetch {
            into: place_to_fetch(&path, &taken),
            again,
            connection,
            path,
        },

        Wanted::Layouts(folder) => Sought::Layouts(Layout::all_in(&folder)),

        Wanted::Hosts => Sought::Hosts(
            env::home_dir()
                .map(|home| hosts_known(&home))
                .unwrap_or_default(),
        ),
    }
}

fn thing_in(found: Found, folder: Option<&Path>, host: &str) -> Option<Thing> {
    match found {
        Found::Commit(link) => Some(Thing {
            link,
            opens: Opens::Nothing,
        }),

        Found::Path(paths) => {
            let folder = folder?;

            paths.into_iter().find_map(|seen| {
                let PathSeen {
                    path,
                    line,
                    column,
                    on,
                } = seen;
                let whole = whole_path(&path, folder)?;

                Some(Thing {
                    link: LinkSeen { address: path, on },
                    opens: Opens::Path(Spot {
                        path: whole,
                        line,
                        column,
                    }),
                })
            })
        }

        Found::Address(link) => {
            let lower = link.address.to_ascii_lowercase();
            let opens = if OPENED.iter().any(|scheme| lower.starts_with(scheme)) {
                Opens::Address
            } else if lower.starts_with(CONNECTED) {
                Opens::Host
            } else if lower.starts_with(NAMES_A_FILE) && folder.is_some() {
                Opens::Path(Spot {
                    path: file_in(&link.address, host).filter(|path| is_there(path))?,
                    line: None,
                    column: None,
                })
            } else {
                return None;
            };

            Some(Thing { link, opens })
        }
    }
}

fn whole_path(path: &str, folder: &Path) -> Option<PathBuf> {
    let whole = match path.strip_prefix("~/") {
        Some(rest) => env::home_dir()?.join(rest),
        None => folder.join(path),
    };

    (whole.is_absolute() && is_there(&whole)).then_some(whole)
}

fn is_there(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|said| said.is_file() || said.is_dir())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use vibeterm_vt::{Found, LinkSeen, PathSeen};

    use super::{Opens, thing_in};

    fn address(address: &str) -> Found {
        Found::Address(LinkSeen {
            address: address.to_owned(),
            on: vec![(0, 0..1)],
        })
    }

    fn opened(found: Found, folder: Option<&Path>) -> Option<Opens> {
        thing_in(found, folder, "here").map(|thing| thing.opens)
    }

    #[test]
    fn only_an_address_of_a_known_kind_is_opened() {
        let here = Some(Path::new("/"));

        assert_eq!(
            opened(address("HTTPS://example.org"), here),
            Some(Opens::Address)
        );
        assert_eq!(opened(address("ssh://box"), here), Some(Opens::Host));

        for sly in [
            "--version",
            "javascript:alert(1)",
            "file://there/etc",
            "file:///dev/null",
            "file:///nowhere/at/all",
            "vscode://x",
        ] {
            assert_eq!(opened(address(sly), here), None, "{sly}");
        }
    }

    #[test]
    fn a_path_is_opened_only_where_it_is_and_never_from_another_machine() {
        let seen = |path: &str| {
            Found::Path(vec![PathSeen {
                path: path.to_owned(),
                line: Some(3),
                column: None,
                on: vec![(0, 0..1)],
            }])
        };
        let folder = Path::new(env!("CARGO_MANIFEST_DIR"));

        assert!(matches!(
            opened(seen("src/main.rs"), Some(folder)),
            Some(Opens::Path(spot)) if spot.path == folder.join("src/main.rs") && spot.line == Some(3)
        ));
        assert_eq!(opened(seen("src/gone.rs"), Some(folder)), None);
        assert_eq!(opened(seen("/dev/null"), Some(folder)), None);
        assert_eq!(opened(seen("/etc"), None), None);
        assert_eq!(opened(address("file:///etc"), None), None);
    }
}
