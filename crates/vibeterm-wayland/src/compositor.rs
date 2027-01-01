use std::collections::BTreeMap;

use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry::{self, WlRegistry},
};

use crate::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    Required,
    Welcome,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protocol {
    pub interface: &'static str,
    pub gives: &'static str,
    pub need: Need,
}

const fn required(interface: &'static str, gives: &'static str) -> Protocol {
    Protocol {
        interface,
        gives,
        need: Need::Required,
    }
}

const fn welcome(interface: &'static str, gives: &'static str) -> Protocol {
    Protocol {
        interface,
        gives,
        need: Need::Welcome,
    }
}

impl Protocol {
    pub const SPOKEN: [Self; 17] = [
        required("wl_compositor", "a surface to draw on"),
        required("xdg_wm_base", "a window"),
        required("wl_seat", "keyboard, pointer and touch"),
        required("wl_data_device_manager", "the clipboard and drops"),
        welcome("wl_shm", "the theme's pointer without cursor-shape"),
        welcome("wp_fractional_scale_manager_v1", "sharp text at 125 %"),
        welcome("wp_viewporter", "sharp text at 125 %"),
        welcome("wp_presentation", "when a frame was seen"),
        welcome("wp_cursor_shape_manager_v1", "the compositor's own pointer"),
        welcome("zwp_text_input_manager_v3", "input methods"),
        welcome(
            "zwp_primary_selection_device_manager_v1",
            "paste by middle click",
        ),
        welcome("zwp_linux_dmabuf_v1", "which GPU the compositor uses"),
        welcome("xdg_activation_v1", "asking for attention"),
        welcome("xdg_system_bell_v1", "the bell's sound, else a flash"),
        welcome(
            "wp_alpha_modifier_v1",
            "hiding a window while a tab strip offers to take it",
        ),
        welcome(
            "xdg_toplevel_drag_manager_v1",
            "a tab dragged out that moves as a window",
        ),
        welcome(
            "ext_background_effect_manager_v1",
            "blurring what is behind a see-through window",
        ),
    ];
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Compositor {
    offered: BTreeMap<String, u32>,
}

impl Compositor {
    pub fn asked() -> Result<Self> {
        let connection =
            Connection::connect_to_env().map_err(|source| Error::NoCompositor { source })?;
        let (globals, _) = registry_queue_init::<Listener>(&connection)
            .map_err(|source| Error::NoRegistry { source })?;

        Ok(Self::offering(globals.contents().with_list(|offered| {
            offered
                .iter()
                .map(|global| (global.interface.clone(), global.version))
                .collect()
        })))
    }

    pub const fn offering(offered: BTreeMap<String, u32>) -> Self {
        Self { offered }
    }

    pub fn version_of(&self, protocol: Protocol) -> Option<u32> {
        self.offered.get(protocol.interface).copied()
    }

    pub fn can_show_vibeterm(&self) -> bool {
        Protocol::SPOKEN
            .into_iter()
            .filter(|protocol| protocol.need == Need::Required)
            .all(|protocol| self.version_of(protocol).is_some())
    }
}

struct Listener;

impl Dispatch<WlRegistry, GlobalListContents> for Listener {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{Compositor, Need, Protocol};

    #[test]
    fn a_compositor_missing_only_what_is_welcome_will_do() {
        let required: BTreeMap<String, u32> = Protocol::SPOKEN
            .into_iter()
            .filter(|protocol| protocol.need == Need::Required)
            .map(|protocol| (protocol.interface.to_owned(), 1))
            .collect();
        let mut without_a_window = required.clone();

        without_a_window.remove("xdg_wm_base");

        assert!(Compositor::offering(required).can_show_vibeterm());
        assert!(!Compositor::offering(without_a_window).can_show_vibeterm());
    }
}
