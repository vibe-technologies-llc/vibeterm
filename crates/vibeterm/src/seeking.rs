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
use vibeterm_vt::{Found, LinkSeen, OwnPatterns, PathSeen, SeenLines};
use vibeterm_wayland::quoted;

use crate::{
    crew,
    house::Environment,
    layouts::Layout,
    news::{Herald, News},
    opening::{Spot, Way, address_to_look_up, file_in},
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
    Own(String),
    Nothing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ByLetters {
    Open,
    Copy,
    Type,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    pub link: LinkSeen,
    pub opens: Opens,
}

impl Thing {
    pub fn typed_as(&self) -> String {
        let address = &self.link.address;
        let is_a_path_as_written = matches!(self.opens, Opens::Path(_))
            && !address.to_ascii_lowercase().starts_with(NAMES_A_FILE);

        if is_a_path_as_written {
            quoted(address)
        } else {
            address.clone()
        }
    }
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
        own: Option<(Arc<OwnPatterns>, SeenLines)>,
        does: ByLetters,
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
        does: ByLetters,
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
            thing: thing_in(found, shell.folder_to_keep().as_deref(), &host),
        },

        Wanted::Everything {
            shell,
            host,
            found,
            own,
            does,
        } => {
            let folder = shell.folder_to_keep();
            let found = match own {
                Some((patterns, seen)) => patterns.put_among(&seen, does == ByLetters::Open, found),

                None => found,
            };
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
                does,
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
            let folder = shell.folder_to_keep();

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

        Found::Own(own) => {
            let opens = own
                .leads_to
                .and_then(|leading| address_to_look_up(&leading.place, &leading.put_in))
                .map_or(Opens::Nothing, Opens::Own);

            Some(Thing {
                link: own.link,
                opens,
            })
        }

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

    use vibeterm_vt::{Found, Leading, LinkSeen, OwnSeen, PathSeen};

    use super::{Opens, Thing, thing_in};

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

    #[test]
    fn a_find_of_ones_own_shows_the_whole_match_and_opens_its_group_encoded() {
        let own = |place: &str| {
            Found::Own(OwnSeen {
                link: LinkSeen {
                    address: "T-a b/c".to_owned(),
                    on: vec![(0, 0..7)],
                },
                leads_to: Some(Leading {
                    place: place.to_owned(),
                    put_in: "a b/c".to_owned(),
                }),
            })
        };

        let led = thing_in(own("https://example.org/{}"), None, "here").unwrap();

        assert_eq!(led.link.address, "T-a b/c");
        assert_eq!(led.typed_as(), "T-a b/c");
        assert_eq!(
            led.opens,
            Opens::Own("https://example.org/a%20b%2Fc".to_owned())
        );
        assert_eq!(opened(own("javascript:{}"), None), Some(Opens::Nothing));
    }

    #[test]
    fn a_path_is_typed_quoted_as_a_dropped_file_is() {
        let typed = |address: &str| {
            let spot = crate::opening::Spot {
                path: "/a".into(),
                line: None,
                column: None,
            };

            Thing {
                link: LinkSeen {
                    address: address.to_owned(),
                    on: Vec::new(),
                },
                opens: Opens::Path(spot),
            }
            .typed_as()
        };

        assert_eq!(typed("a (1).txt"), "'a (1).txt'");
        assert_eq!(typed("src/main.rs"), "src/main.rs");
        assert_eq!(typed("file:///a(1)"), "file:///a(1)");
    }
}
