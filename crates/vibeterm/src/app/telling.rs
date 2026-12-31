use std::{iter, path::PathBuf};

use vibeterm_pty::Program;
use vibeterm_ui::{PaneId, Side, TabId};
use vibeterm_vt::{Pasting, pasted};

use super::App;
use crate::{
    error::Error,
    telling::{Opened, PaneListing, Refusal, TabListing, Target, ToldOrder, WindowListing},
};

impl App {
    pub(super) fn take_told(&mut self, order: ToldOrder) {
        if !self.has_started {
            self.pending_told.push(order);
            return;
        }

        self.perform_told(order);
    }

    pub(super) fn flush_pending_told(&mut self) {
        let pending = std::mem::take(&mut self.pending_told);

        for order in pending {
            self.perform_told(order);
        }
    }

    pub(super) fn sync_tabs(&self) {
        let tabs = self
            .tabs
            .open()
            .iter()
            .filter(|tab| !self.is_a_guest(tab.id))
            .map(|tab| tab.id);

        self.house.set_window_tabs(self.id, tabs);
    }

    fn perform_told(&mut self, order: ToldOrder) {
        match order {
            ToldOrder::List { reply } => {
                reply.send(self.listing());
            }

            ToldOrder::OpenTab {
                target,
                folder,
                execute,
                reply,
            } => {
                let result = self.told_open_tab(target, folder, execute);

                reply.send(result);
            }

            ToldOrder::Split {
                pane,
                side,
                folder,
                execute,
                reply,
            } => {
                let result = self.told_split(pane, side, folder, execute);

                reply.send(result);
            }

            ToldOrder::Focus {
                target,
                token,
                reply,
            } => {
                let result = self.told_focus(target, token);

                reply.send(result);
            }

            ToldOrder::Send {
                pane,
                text,
                enter,
                reply,
            } => {
                let result = self.told_send(pane, &text, enter);

                reply.send(result);
            }
        }
    }

    fn listing(&self) -> WindowListing {
        let focused_tab = self.tabs.focused().id;
        let tabs = self
            .tabs
            .open()
            .iter()
            .filter(|tab| !self.is_a_guest(tab.id))
            .map(|tab| {
                let focused_pane = tab.focused();
                let panes = tab
                    .panes()
                    .iter()
                    .map(|pane| PaneListing {
                        id: pane.id.raw(),
                        title: pane.name.whole.clone(),
                        folder: self
                            .open
                            .get(&pane.id)
                            .and_then(|open| open.shell.known_folder())
                            .map(|path| path.display().to_string()),
                        host: pane.host.as_ref().map(|host| host.name.clone()),
                        focused: pane.id == focused_pane,
                    })
                    .collect();

                TabListing {
                    id: tab.id.raw(),
                    title: tab.name().whole.clone(),
                    focused: tab.id == focused_tab,
                    panes,
                }
            })
            .collect();

        WindowListing {
            id: self.id.raw(),
            focused: self.is_focused,
            tabs,
        }
    }

    fn told_open_tab(
        &mut self,
        target: Target,
        folder: Option<PathBuf>,
        execute: Vec<std::ffi::OsString>,
    ) -> Result<Opened, Refusal> {
        let reference = match target {
            Target::Pane(raw) => {
                let pane = PaneId::from_raw(raw);

                if !self.open.contains_key(&pane) {
                    return Err(Refusal::NoSuchPane { id: raw });
                }

                pane
            }

            Target::Tab(raw) => {
                let tab = TabId::from_raw(raw);
                let Some(tab) = self.tabs.tab(tab) else {
                    return Err(Refusal::NoSuchTab { id: raw });
                };

                tab.focused()
            }

            Target::Window(_) | Target::Default => self.focused_pane(),
        };
        let folder = folder.or_else(|| {
            self.open
                .get(&reference)
                .and_then(|open| open.shell.folder_to_keep())
        });
        let program = program_from(execute).unwrap_or_else(|| self.usual_program());

        self.leave_the_settings();

        match self.open_tab_now_result(&program, None, folder) {
            Ok((tab, pane)) => {
                self.house.focused_window(self.id);
                self.sync_tabs();

                Ok(Opened {
                    window: self.id.raw(),
                    tab: tab.raw(),
                    pane: pane.raw(),
                })
            }

            Err(error) => Err(Refusal::CouldNotStart {
                program: program.path,
                code: os_error_code(&error),
            }),
        }
    }

    fn told_split(
        &mut self,
        pane: Option<PaneId>,
        side: Side,
        folder: Option<PathBuf>,
        execute: Vec<std::ffi::OsString>,
    ) -> Result<Opened, Refusal> {
        let beside = match pane {
            Some(pane) => {
                if self.tabs.tab_of(pane).is_none() || !self.open.contains_key(&pane) {
                    return Err(Refusal::NoSuchPane { id: pane.raw() });
                }

                self.leave_the_settings();
                self.focus_pane(pane);
                pane
            }

            None => {
                self.leave_the_settings();
                self.focused_pane()
            }
        };

        self.lay_out();

        if !self.layout.has_room_beside(beside, side, &self.measure) {
            return Err(Refusal::NoRoomToSplit);
        }

        let folder = folder.or_else(|| {
            self.open
                .get(&beside)
                .and_then(|open| open.shell.folder_to_keep())
        });
        let program = program_from(execute).unwrap_or_else(|| self.usual_program());

        match self.split_now_result(&program, None, side, folder) {
            Ok((tab, new_pane)) => {
                self.house.focused_window(self.id);
                self.sync_tabs();

                Ok(Opened {
                    window: self.id.raw(),
                    tab: tab.raw(),
                    pane: new_pane.raw(),
                })
            }

            Err(error) => Err(Refusal::CouldNotStart {
                program: program.path,
                code: os_error_code(&error),
            }),
        }
    }

    fn told_focus(&mut self, target: Target, token: Option<String>) -> Result<(), Refusal> {
        match target {
            Target::Window(_) | Target::Default => {}

            Target::Tab(raw) => {
                let tab = TabId::from_raw(raw);

                if self.tabs.tab(tab).is_none() {
                    return Err(Refusal::NoSuchTab { id: raw });
                }

                self.leave_the_settings();
                self.focus(tab);
            }

            Target::Pane(raw) => {
                let pane = PaneId::from_raw(raw);

                if self.tabs.tab_of(pane).is_none() || !self.open.contains_key(&pane) {
                    return Err(Refusal::NoSuchPane { id: raw });
                }

                self.leave_the_settings();
                self.focus_pane(pane);
            }
        }

        if let Some(token) = token {
            self.window.come_forward(token);
        }

        self.house.focused_window(self.id);
        self.is_stale = true;
        self.is_urgent = true;
        Ok(())
    }

    fn told_send(&mut self, pane: Option<PaneId>, text: &str, enter: bool) -> Result<(), Refusal> {
        let pane = pane.unwrap_or_else(|| self.focused_pane());
        let Some(open) = self.open.get(&pane) else {
            return Err(Refusal::NoSuchPane { id: pane.raw() });
        };

        if open.shell.has_ended() || open.is_lost {
            return Err(Refusal::PaneEnded { id: pane.raw() });
        }

        if open.secret.is_some() {
            return Err(Refusal::AsksForPassword);
        }

        if open.shell.hides_what_is_typed() {
            return Err(Refusal::HidesInput);
        }

        if let Some(host) = self.is_production(pane) {
            return Err(Refusal::ProductionHost {
                host: host.name.clone(),
            });
        }

        let bytes = {
            let mut terminal = open.shell.terminal();

            let modes = *terminal.modes();

            if !enter && Pasting::of(text, &modes).runs_at_once {
                return Err(Refusal::WouldRunWithoutEnter);
            }

            let mut bytes = if text.is_empty() {
                Vec::new()
            } else {
                pasted(text, &modes)
            };

            if enter {
                bytes.push(b'\r');
            }

            terminal.show_the_end();
            bytes
        };

        open.shell.write(&bytes);
        self.stage.touched(pane);
        Ok(())
    }
}

fn program_from(execute: Vec<std::ffi::OsString>) -> Option<Program> {
    let mut parts = execute.into_iter();

    let path = parts.next()?;

    Some(Program {
        path: path.into(),
        args: parts.collect(),
        environment: Vec::new(),
    })
}

fn os_error_code(error: &Error) -> Option<i32> {
    iter::successors(Some(error as &dyn std::error::Error), |error| {
        error.source()
    })
    .find_map(|error| error.downcast_ref::<std::io::Error>()?.raw_os_error())
}
