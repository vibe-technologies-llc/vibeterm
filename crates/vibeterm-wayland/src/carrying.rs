use std::process;

use wayland_client::protocol::wl_data_source::WlDataSource;
use wayland_protocols::xdg::{
    shell::client::xdg_toplevel::XdgToplevel,
    toplevel_drag::v1::client::xdg_toplevel_drag_v1::XdgToplevelDragV1,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carried {
    Taken,
    Over,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dragged {
    Over { x: f64, y: f64 },
    Left,
    Dropped,
}

#[derive(Clone, Debug)]
pub struct Carrier {
    pub(crate) source: WlDataSource,
    pub(crate) window: Option<XdgToplevelDragV1>,
}

#[derive(Clone, Debug)]
pub struct Hung {
    pub from: Carrier,
    pub at: (i32, i32),
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct OfATab;

impl Carrier {
    pub fn moves_windows(&self) -> bool {
        self.window.is_some()
    }

    pub(crate) fn hang(&self, window: &XdgToplevel, at: (i32, i32)) {
        if let Some(carried) = &self.window {
            carried.attach(window, at.0, at.1);
        }
    }

    pub(crate) fn let_go(&self) {
        if let Some(carried) = &self.window {
            carried.destroy();
        }

        self.source.destroy();
    }
}

pub(crate) fn kind_of_a_tab() -> String {
    format!("application/x-vibeterm-tab-{}", process::id())
}
