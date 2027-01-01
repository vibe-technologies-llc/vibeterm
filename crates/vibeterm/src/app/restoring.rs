use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use vibeterm_core::GridSize;
use vibeterm_pty::Program;
use vibeterm_ui::{Pane, PaneId, Rect, Side, Split, Tab, Tabs};
use vibeterm_vt::Settings;

use super::{App, NAME};
use crate::{
    error::Result,
    layout::{Arranged, Layout},
    record::{Leaf, SavedSplit, SavedTab, SavedWindow},
    shell::Shell,
};

const RECORDS_AFTER: Duration = Duration::from_millis(500);

pub(super) struct RestoredTab {
    pub tab: Tab,
    pub shells: Vec<(PaneId, Arc<Shell>)>,
    pub commands: Vec<(PaneId, String)>,
}

impl App {
    pub(super) fn restore_the_first(&mut self, saved: SavedWindow) -> Result<()> {
        let program = self.usual_program();
        let arranged = self.dress.arranged(false);
        let tab_count = saved.tabs.len();

        let body = self.body_with(tab_count, &arranged);
        let wanted_tab = saved.focused.min(tab_count.saturating_sub(1));

        let mut order: Vec<usize> = Vec::with_capacity(tab_count);

        if tab_count > 0 {
            order.push(wanted_tab);

            for index in 0..tab_count {
                if index != wanted_tab {
                    order.push(index);
                }
            }
        }

        let mut slots: Vec<Option<RestoredTab>> = (0..tab_count).map(|_| None).collect();
        let mut saved_tabs: Vec<Option<SavedTab>> = saved.tabs.into_iter().map(Some).collect();

        for index in order {
            if let Some(saved_tab) = saved_tabs[index].take() {
                slots[index] = self.restore_tab(saved_tab, &program, &arranged, body);
            }
        }

        let mut restored_tabs: Vec<Tab> = Vec::new();
        let mut restored_shells: Vec<(PaneId, Arc<Shell>)> = Vec::new();
        let mut focused_index = 0;

        for (index, slot) in slots.into_iter().enumerate() {
            if let Some(RestoredTab { tab, shells, .. }) = slot {
                if index == wanted_tab {
                    focused_index = restored_tabs.len();
                }

                restored_tabs.push(tab);
                restored_shells.extend(shells);
            }
        }

        if restored_tabs.is_empty() {
            return self.start_the_first();
        }

        let mut tabs_iter = restored_tabs.into_iter();

        let mut tabs = Tabs::with(tabs_iter.next().unwrap());

        for (place, tab) in tabs_iter.enumerate() {
            tabs.insert(tab, place + 1);
        }

        tabs.focus_at(focused_index);
        self.tabs = tabs;

        for (pane, shell) in restored_shells {
            self.keep(pane, shell, None);
        }

        self.lay_out();
        self.is_stale = true;
        self.is_urgent = true;
        self.record_dirty = true;
        Ok(())
    }

    pub(super) fn body_with(&self, tabs: usize, arranged: &Arranged) -> Rect {
        self.layout.body_with(
            tabs,
            self.extent.states.is_full_screen,
            arranged,
            &self.measure,
        )
    }

    pub(super) fn body_with_one_tab_more(&self, arranged: &Arranged) -> Rect {
        let aside = self.panel_aside.is_some() && !self.extent.states.is_full_screen;

        self.body_with(self.tabs.open().len() + 1 + usize::from(aside), arranged)
    }

    pub(super) fn restore_tab(
        &self,
        saved_tab: SavedTab,
        program: &Program,
        arranged: &Arranged,
        body: Rect,
    ) -> Option<RestoredTab> {
        let shape = saved_tab.split.into_shape();
        let mut leaves: Vec<(PaneId, Option<PathBuf>)> = Vec::new();
        let mut commands = Vec::new();

        let provisional_split = Split::from_shape(shape, &mut |leaf| {
            let id = PaneId::another();

            leaves.push((id, leaf.folder.map(PathBuf::from)));
            commands.extend(leaf.command.map(|command| (id, command)));
            Some(id)
        })?;
        let wanted_focused = leaves
            .get(saved_tab.focused)
            .map_or(leaves[0].0, |(id, _)| *id);

        let provisional_tab = build_tab(
            &leaves.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            provisional_split.clone(),
            wanted_focused,
            saved_tab.filled,
            None,
        )?;
        let grids: HashMap<PaneId, GridSize> = self
            .layout
            .grids_of(&provisional_tab, body, &self.measure, arranged)
            .into_iter()
            .collect();

        let mut pane_order: Vec<usize> = Vec::with_capacity(leaves.len());
        let focused_leaf = saved_tab.focused.min(leaves.len().saturating_sub(1));

        pane_order.push(focused_leaf);

        for index in 0..leaves.len() {
            if index != focused_leaf {
                pane_order.push(index);
            }
        }

        let mut started: HashMap<PaneId, Arc<Shell>> = HashMap::new();
        let colours = self.dress.colours();
        let address = self.address();

        for index in pane_order {
            let (pane, folder) = &leaves[index];
            let folder = folder.as_deref();
            let size = grids.get(pane).copied().unwrap_or(GridSize::CLASSIC);
            let settings = Settings {
                size,
                cell: self.layout.cell,
                scrollback_lines: self.dress.config.terminal.scrollback_lines,
                cursor: self.cursor_shape(),
                cursor_blinks: self.dress.config.cursor.blink,
            };

            match Shell::start(
                *pane,
                program,
                folder,
                self.environment.as_ref(),
                settings,
                colours.clone(),
                address.clone(),
            ) {
                Ok(shell) => {
                    shell
                        .terminal()
                        .break_words_at(&self.dress.config.terminal.word_breaks);
                    started.insert(*pane, shell);
                }

                Err(error) => {
                    tracing::warn!(
                        error = &error as &dyn std::error::Error,
                        "a restored pane could not be started"
                    );
                }
            }
        }

        let shape_of_ids = provisional_split.shape(&mut |id| id);
        let split = Split::from_shape(shape_of_ids, &mut |id| {
            started.contains_key(&id).then_some(id)
        })?;
        let surviving = split.panes();
        let focused = if started.contains_key(&wanted_focused) {
            wanted_focused
        } else {
            split.first()
        };

        let tab = build_tab(
            &surviving,
            split,
            focused,
            saved_tab.filled,
            saved_tab.name.as_deref(),
        )?;
        let shells = surviving
            .into_iter()
            .filter_map(|id| started.remove(&id).map(|shell| (id, shell)))
            .collect();

        Some(RestoredTab {
            tab,
            shells,
            commands,
        })
    }

    pub(super) fn snapshot(&self) -> Option<SavedWindow> {
        let visible: Vec<&Tab> = self
            .tabs
            .open()
            .iter()
            .filter(|tab| !self.is_a_guest(tab.id) && !self.is_a_transfer(tab))
            .collect();

        if visible.is_empty() {
            return None;
        }

        let arranged = self.dress.arranged(false);
        let cells = Layout::cells_for(
            self.floating,
            visible.len(),
            &self.extent,
            self.cell,
            &arranged,
            &self.measure,
        );
        let focused_tab = self.tabs.focused().id;
        let focused = visible
            .iter()
            .position(|tab| tab.id == focused_tab)
            .unwrap_or(0);

        let tabs = visible
            .into_iter()
            .map(|tab| {
                self.tab_for_record(tab, |pane| Leaf {
                    folder: self.folder_for_record(pane),
                    command: None,
                })
            })
            .collect();

        Some(SavedWindow {
            columns: cells.columns.get(),
            rows: cells.rows.get(),
            maximized: self.extent.states.is_maximized,
            full_screen: self.extent.states.is_full_screen,
            focused,
            tabs,
        })
    }

    fn is_a_transfer(&self, tab: &Tab) -> bool {
        !tab.is_split()
            && self
                .open
                .get(&tab.focused())
                .is_some_and(|open| open.transfer.is_some())
    }

    pub(super) fn tab_for_record(&self, tab: &Tab, leaf_of: impl Fn(PaneId) -> Leaf) -> SavedTab {
        let mut panes = Vec::new();

        let shape = tab.split().shape(&mut |pane| {
            panes.push(pane);
            leaf_of(pane)
        });
        let focused = panes
            .iter()
            .position(|pane| *pane == tab.focused())
            .unwrap_or(0);

        SavedTab {
            name: tab.given_name().map(str::to_owned),
            focused,
            filled: tab.is_filled_by_one && tab.is_split(),
            split: SavedSplit::from_shape(shape),
        }
    }

    pub(super) fn folder_for_record(&self, pane: PaneId) -> Option<String> {
        let open = self.open.get(&pane)?;

        if open.connection.is_some() {
            return None;
        }

        open.shell
            .folder_to_keep()
            .and_then(|path| path.into_os_string().into_string().ok())
    }

    fn is_recorded(&self) -> bool {
        self.dress.config.window.restore && self.house.is_recording() && !self.open.is_empty()
    }

    pub(super) fn record_later(&mut self) {
        if std::mem::take(&mut self.record_dirty) && self.is_recorded() {
            self.records_at
                .get_or_insert_with(|| Instant::now() + RECORDS_AFTER);
        }
    }

    pub(super) fn record_when_due(&mut self, now: Instant) {
        if self.records_at.take_if(|due| *due <= now).is_some() {
            self.record_window();
        }
    }

    pub(super) fn record_window(&self) {
        if !self.is_recorded() {
            return;
        }

        if let Some(window) = self.snapshot() {
            self.house.record_window(self.id, window);
        }
    }
}

fn build_tab(
    panes: &[PaneId],
    split: Split,
    focused: PaneId,
    filled: bool,
    name: Option<&str>,
) -> Option<Tab> {
    let mut panes = panes.iter().copied();

    let first = panes.next()?;
    let mut tab = Tab::of(pane_with_id(first));

    for id in panes {
        let beside = tab.focused();

        tab.join(Tab::of(pane_with_id(id)), beside, Side::Right);
    }

    *tab.split_mut() = split;
    tab.focus(focused);
    tab.is_filled_by_one = filled && tab.is_split();

    if let Some(name) = name {
        tab.rename(name);
    }

    Some(tab)
}

fn pane_with_id(id: PaneId) -> Pane {
    let mut pane = Pane::new(NAME.to_owned());

    pane.id = id;
    pane
}
