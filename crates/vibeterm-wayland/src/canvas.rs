use wayland_client::{
    Connection, Proxy, QueueHandle,
    protocol::{wl_region::WlRegion, wl_surface::WlSurface},
};
use wayland_protocols::{
    wp::{
        alpha_modifier::v1::client::wp_alpha_modifier_surface_v1::WpAlphaModifierSurfaceV1,
        presentation_time::client::wp_presentation::WpPresentation,
        viewporter::client::wp_viewport::WpViewport,
    },
    xdg::shell::client::xdg_surface::XdgSurface,
};

use crate::{state::State, window::SCALE_ONE};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub serial: Option<u32>,
    pub width: u32,
    pub height: u32,
    pub margins: Margins,
    pub grip: u32,
    pub scale: u32,
    pub is_opaque: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Margins {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}

impl Margins {
    pub fn all(length: u32) -> Self {
        Self {
            left: length,
            right: length,
            top: length,
            bottom: length,
        }
    }

    pub fn is_empty(self) -> bool {
        self == Self::default()
    }
}

#[derive(Clone, Debug)]
pub struct Canvas {
    pub(crate) connection: Connection,
    pub(crate) surface: WlSurface,
    pub(crate) window: XdgSurface,
    pub(crate) viewport: Option<WpViewport>,
    pub(crate) presentation: Option<WpPresentation>,
    pub(crate) veil: Option<WpAlphaModifierSurfaceV1>,
    pub(crate) compositor: wayland_client::protocol::wl_compositor::WlCompositor,
    pub(crate) queue: QueueHandle<State>,
    pub(crate) acknowledged: Option<u32>,
}

impl Canvas {
    pub fn connection(&self) -> &Connection {
        &self.connection
    }

    pub fn surface(&self) -> &WlSurface {
        &self.surface
    }

    pub fn prepare(&mut self, shown: &Shown, wants_the_time: bool) {
        let Margins {
            left,
            right,
            top,
            bottom,
        } = shown.margins;

        let whole = (shown.width + left + right, shown.height + top + bottom);

        self.window.set_window_geometry(
            left as i32,
            top as i32,
            shown.width as i32,
            shown.height as i32,
        );

        if let Some(serial) = shown.serial
            && self.acknowledged != shown.serial
        {
            self.window.ack_configure(serial);
            self.acknowledged = shown.serial;
        }

        match &self.viewport {
            Some(viewport) => viewport.set_destination(whole.0 as i32, whole.1 as i32),

            None if self.surface.version() >= 3 => {
                self.surface
                    .set_buffer_scale((shown.scale / SCALE_ONE).max(1) as i32);
            }

            None => {}
        }

        let touched = self.region();
        let grip = |margin: u32| margin.min(shown.grip);

        touched.add(
            (left - grip(left)) as i32,
            (top - grip(top)) as i32,
            (shown.width + grip(left) + grip(right)) as i32,
            (shown.height + grip(top) + grip(bottom)) as i32,
        );
        self.surface.set_input_region(Some(&touched));
        touched.destroy();

        if shown.is_opaque {
            let opaque = self.region();

            opaque.add(0, 0, whole.0 as i32, whole.1 as i32);
            self.surface.set_opaque_region(Some(&opaque));
            opaque.destroy();
        } else {
            self.surface.set_opaque_region(None);
        }

        self.ask_when_seen(wants_the_time);
    }

    pub fn show_through(&self, presence: f32) {
        if let Some(veil) = &self.veil {
            veil.set_multiplier((f64::from(presence.clamp(0.0, 1.0)) * f64::from(u32::MAX)) as u32);
        }
    }

    pub fn ask_when_seen(&self, wants_the_time: bool) {
        self.surface.frame(&self.queue, ());

        if wants_the_time && let Some(presentation) = &self.presentation {
            presentation.feedback(&self.surface, &self.queue, ());
        }
    }

    fn region(&self) -> WlRegion {
        self.compositor.create_region(&self.queue, ())
    }
}
