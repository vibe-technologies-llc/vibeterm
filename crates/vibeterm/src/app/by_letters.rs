use std::sync::Arc;

use vibeterm_core::KeyEvent;
use vibeterm_ui::{Label, Labelled, Labels, PaneId, Question};
use vibeterm_vt::LinkSeen;
use vibeterm_wayland::Clipboard;

use super::{App, Asking, Sees, Sought, Thing};
use crate::{
    opening::{Way, by_the_desktop, started_beside},
    remote::Connection,
    seeking::{ByLetters, Opens},
    transfer::Transfer,
};

const NOTHING_FOUND: &str = "There is nothing on screen to label";

pub(super) struct Labelling {
    pane: PaneId,
    does: ByLetters,
    links: LinkSeen,
    labels: Labels<Thing>,
}

impl App {
    pub(super) fn label_what_is_seen(&mut self, does: ByLetters) {
        let Some(shell) = self.shell() else {
            return;
        };
        let labels = &self.dress.labels;

        let (found, own) = {
            let terminal = shell.terminal();
            let own = (!labels.is_empty()).then(|| (Arc::clone(labels), terminal.lines_seen()));

            (terminal.everything_found(), own)
        };

        self.leave_the_search();
        self.seeker.ask(Sees::Everything {
            shell,
            host: self.host.clone(),
            found,
            own,
            does,
        });
    }

    pub(super) fn take_what_is_sought(&mut self, sought: Sought) {
        match sought {
            Sought::Under { pane, thing } => self.take_a_thing_under(pane, thing),

            Sought::Hosts(hosts) => self.hosts = hosts,
            Sought::Layouts(layouts) => self.layouts = layouts,

            Sought::PlaceToFetch {
                connection,
                path,
                into,
                again,
            } => match (into, again) {
                (Some(into), Some(pane)) => {
                    self.start_again(pane, Some(Transfer::Fetch { path, into }));
                }

                (Some(into), None) => self.transfer(connection, Transfer::Fetch { path, into }),
                (None, _) => self.say("There is no folder to download to"),
            },

            Sought::Menu {
                asked,
                thing,
                folder,
            } => self.take_what_the_menu_waits_for(asked, thing, folder),

            Sought::Everything { pane, things, does } => self.label(pane, things, does),

            Sought::Way { way, name } => match way {
                Way::InATab(program) => {
                    self.open_tab_with(&program, None, None);
                }

                Way::BesideIt(program) => started_beside(&program, None),

                Way::ItsFolder(folder) => {
                    started_beside(&by_the_desktop(folder.as_os_str()), None);
                    self.say(&format!(
                        "Only the folder of {} is opened, since a file of its kind may run",
                        name.display()
                    ));
                }
            },
        }
    }

    fn label(&mut self, pane: PaneId, things: Vec<Thing>, does: ByLetters) {
        let is_in_the_way = self.question.is_some() || self.panel.is_some();

        if pane != self.focused_pane() || is_in_the_way {
            return;
        }

        if things.is_empty() {
            self.say_briefly(NOTHING_FOUND);
            return;
        }

        self.labels = Some(Labelling {
            pane,
            does,
            links: LinkSeen {
                address: String::new(),
                on: things
                    .iter()
                    .flat_map(|thing| thing.link.on.iter().cloned())
                    .collect(),
            },
            labels: Labels::on(things),
        });
        self.is_stale = true;
        self.is_urgent = true;
    }

    pub(super) fn type_a_label(&mut self, event: &KeyEvent) {
        let Some(labelling) = &mut self.labels else {
            return;
        };
        let labelled = labelling.labels.typed(event);
        let (does, pane) = (labelling.does, labelling.pane);

        self.is_stale = true;
        self.is_urgent = true;

        match labelled {
            Labelled::Nothing => {}
            Labelled::Left => self.labels = None,

            Labelled::Chosen(thing) => {
                self.labels = None;

                match does {
                    ByLetters::Open => self.open_a_thing(thing),
                    ByLetters::Copy => self.copy_a_thing(&thing),
                    ByLetters::Type => self.type_a_thing(pane, &thing),
                }
            }
        }
    }

    fn type_a_thing(&mut self, pane: PaneId, thing: &Thing) {
        if pane == self.focused_pane() {
            self.paste(&thing.typed_as());
        }
    }

    pub(super) fn copy_a_thing(&mut self, thing: &Thing) {
        self.window.copy(Clipboard::Clipboard, &thing.link.address);
        self.say_briefly(&format!("Copied {}", thing.link.address));
    }

    pub(super) fn open_a_thing(&mut self, thing: Thing) {
        match thing.opens {
            Opens::Nothing => self.copy_a_thing(&thing),

            Opens::Address => {
                started_beside(&by_the_desktop(thing.link.address.as_ref()), None);
            }

            Opens::Own(address) => {
                started_beside(&by_the_desktop(address.as_ref()), None);
            }

            Opens::Path(spot) => self.seeker.ask(Sees::Way {
                spot,
                editor: self.dress.config.terminal.editor.clone(),
                environment: self.environment.clone(),
            }),

            Opens::Host => match Connection::to(&thing.link.address) {
                Err(refusal) => self.say_what_failed(&refusal),

                Ok(connection) => {
                    self.question = Some(
                        Question::new(
                            "Connect by ssh?".to_owned(),
                            "A link on screen asks for it, to this host:".to_owned(),
                            "Connect",
                            Asking::Connect(connection.clone()),
                        )
                        .or("Cancel")
                        .showing(connection.spelled_out().into_iter()),
                    );
                    self.is_stale = true;
                }
            },
        }
    }

    pub(super) fn address_pointed_at(&self) -> Option<&str> {
        self.pointer
            .link
            .as_ref()
            .filter(|thing| matches!(thing.opens, Opens::Address | Opens::Host))
            .map(|thing| thing.link.address.as_str())
    }

    pub(super) fn labels_on(&self, pane: PaneId) -> Vec<Label> {
        self.labels
            .as_ref()
            .filter(|labelling| labelling.pane == pane)
            .map(|labelling| {
                labelling.labels.shown(|thing| {
                    thing
                        .link
                        .on
                        .first()
                        .map(|(line, columns)| (*line, columns.start))
                })
            })
            .unwrap_or_default()
    }

    pub(super) fn links_labelled(&self, pane: PaneId) -> Option<LinkSeen> {
        self.labels
            .as_ref()
            .filter(|labelling| labelling.pane == pane)
            .map(|labelling| labelling.links.clone())
    }
}
