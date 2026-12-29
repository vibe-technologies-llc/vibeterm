use std::sync::Arc;

use ash::{khr, vk};
use wayland_client::{Connection, Proxy, protocol::wl_surface::WlSurface};

use crate::{
    error::{Error, Op, Result},
    instance::Instance,
};

pub(crate) struct Surface {
    pub raw: vk::SurfaceKHR,
    calls: khr::surface::Instance,
    _instance: Arc<Instance>,
    _shown_on: WlSurface,
    _connection: Connection,
}

impl Surface {
    pub fn of(
        instance: &Arc<Instance>,
        connection: &Connection,
        shown_on: &WlSurface,
    ) -> Result<Self> {
        let display = connection.backend().display_ptr();
        let pointer = shown_on.id().as_ptr();

        if pointer.is_null() || display.is_null() {
            return Err(Error::SurfaceGone);
        }

        let asked = vk::WaylandSurfaceCreateInfoKHR::default()
            .display(display.cast())
            .surface(pointer.cast());
        let maker = khr::wayland_surface::Instance::new(&instance.loader, &instance.raw);

        let raw = unsafe { maker.create_wayland_surface(&asked, None) }
            .map_err(Op::CreatingTheSurface.failed())?;

        Ok(Self {
            raw,
            calls: khr::surface::Instance::new(&instance.loader, &instance.raw),
            _instance: Arc::clone(instance),
            _shown_on: shown_on.clone(),
            _connection: connection.clone(),
        })
    }

    pub fn is_shown_by(&self, device: vk::PhysicalDevice, family: u32) -> bool {
        unsafe {
            self.calls
                .get_physical_device_surface_support(device, family, self.raw)
        }
        .unwrap_or(false)
    }

    pub fn capabilities(&self, device: vk::PhysicalDevice) -> Result<vk::SurfaceCapabilitiesKHR> {
        unsafe {
            self.calls
                .get_physical_device_surface_capabilities(device, self.raw)
        }
        .map_err(lost_or(Op::AskingTheSurface))
    }

    pub fn formats(&self, device: vk::PhysicalDevice) -> Result<Vec<vk::SurfaceFormatKHR>> {
        unsafe {
            self.calls
                .get_physical_device_surface_formats(device, self.raw)
        }
        .map_err(lost_or(Op::AskingTheSurface))
    }

    pub fn modes(&self, device: vk::PhysicalDevice) -> Result<Vec<vk::PresentModeKHR>> {
        unsafe {
            self.calls
                .get_physical_device_surface_present_modes(device, self.raw)
        }
        .map_err(lost_or(Op::AskingTheSurface))
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe { self.calls.destroy_surface(self.raw, None) };
    }
}

pub(crate) fn lost_or(op: Op) -> impl FnOnce(vk::Result) -> Error {
    move |source| match source {
        vk::Result::ERROR_SURFACE_LOST_KHR => Error::SurfaceGone,
        source => op.failed()(source),
    }
}
