use std::{
    ffi::{CStr, c_char, c_void},
    sync::Arc,
};

use ash::{Entry, ext, khr, vk};
use parking_lot::Mutex;

use crate::{
    error::{Error, Op, Result},
    version::{BASELINE, Version},
};

const NAME: &CStr = c"vibeterm";
const VALIDATION: &CStr = c"VK_LAYER_KHRONOS_validation";
const BEFORE_VERSIONS_COULD_BE_ASKED: u32 = vk::API_VERSION_1_0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Discrete,
    Integrated,
    Virtual,
    Software,
    Other,
}

impl Kind {
    pub(crate) const fn of(kind: vk::PhysicalDeviceType) -> Self {
        match kind {
            vk::PhysicalDeviceType::DISCRETE_GPU => Self::Discrete,
            vk::PhysicalDeviceType::INTEGRATED_GPU => Self::Integrated,
            vk::PhysicalDeviceType::VIRTUAL_GPU => Self::Virtual,
            vk::PhysicalDeviceType::CPU => Self::Software,
            _ => Self::Other,
        }
    }

    const fn woken_last(self) -> u8 {
        match self {
            Self::Integrated => 0,
            Self::Virtual => 1,
            Self::Other => 2,
            Self::Discrete => 3,
            Self::Software => 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Adapter {
    pub name: String,
    pub kind: Kind,
    pub version: Version,
}

impl Adapter {
    pub fn can_draw_vibeterm(&self) -> bool {
        self.version >= BASELINE
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub named: Option<String>,
    pub compositors: Option<u64>,
}

struct Checking {
    messenger: vk::DebugUtilsMessengerEXT,
    calls: ext::debug_utils::Instance,
    complaints: Box<Mutex<Vec<String>>>,
}

pub struct Instance {
    pub(crate) raw: ash::Instance,
    checking: Option<Checking>,
    pub(crate) loader: Entry,
}

impl Instance {
    pub fn open() -> Result<Self> {
        Self::opened(false)
    }

    pub fn open_checked() -> Result<Self> {
        Self::opened(true)
    }

    fn opened(is_checked: bool) -> Result<Self> {
        let loader = unsafe { Entry::load() }.map_err(|source| Error::LoaderMissing {
            source: Box::new(source),
        })?;
        let offered = unsafe { loader.try_enumerate_instance_version() }
            .map_err(Op::AskingTheLoaderItsVersion.failed())?
            .unwrap_or(BEFORE_VERSIONS_COULD_BE_ASKED);
        let found = Version::unpacked(offered);

        if found < BASELINE {
            return Err(Error::LoaderTooOld {
                found,
                needed: BASELINE,
            });
        }

        let has_extension = |layer: Option<&CStr>, wanted: &CStr| {
            unsafe { loader.enumerate_instance_extension_properties(layer) }
                .unwrap_or_default()
                .iter()
                .any(|offered| offered.extension_name_as_c_str() == Ok(wanted))
        };
        let has_validation = is_checked
            && unsafe { loader.enumerate_instance_layer_properties() }
                .unwrap_or_default()
                .iter()
                .any(|layer| layer.layer_name_as_c_str() == Ok(VALIDATION));

        let mut extensions: Vec<*const c_char> = [khr::surface::NAME, khr::wayland_surface::NAME]
            .into_iter()
            .filter(|name| has_extension(None, name))
            .map(CStr::as_ptr)
            .collect();
        let mut layers = Vec::new();

        if has_validation {
            layers.push(VALIDATION.as_ptr());
            extensions.push(ext::debug_utils::NAME.as_ptr());
        }

        let application = vk::ApplicationInfo::default()
            .application_name(NAME)
            .engine_name(NAME)
            .api_version(BASELINE.packed());
        let asked = vk::InstanceCreateInfo::default()
            .application_info(&application)
            .enabled_extension_names(&extensions)
            .enabled_layer_names(&layers);
        let raw = unsafe { loader.create_instance(&asked, None) }
            .map_err(Op::CreatingTheInstance.failed())?;

        let mut instance = Self {
            raw,
            checking: None,
            loader,
        };

        if has_validation {
            instance.listen()?;
        }

        Ok(instance)
    }

    fn listen(&mut self) -> Result<()> {
        let calls = ext::debug_utils::Instance::new(&self.loader, &self.raw);
        let complaints = Box::new(Mutex::new(Vec::new()));
        let asked = vk::DebugUtilsMessengerCreateInfoEXT::default()
            .message_severity(
                vk::DebugUtilsMessageSeverityFlagsEXT::ERROR
                    | vk::DebugUtilsMessageSeverityFlagsEXT::WARNING,
            )
            .message_type(vk::DebugUtilsMessageTypeFlagsEXT::VALIDATION)
            .pfn_user_callback(Some(complained))
            .user_data((&raw const *complaints).cast_mut().cast());

        let messenger = unsafe { calls.create_debug_utils_messenger(&asked, None) }
            .map_err(Op::CreatingTheInstance.failed())?;

        self.checking = Some(Checking {
            messenger,
            calls,
            complaints,
        });
        Ok(())
    }

    pub fn is_checked(&self) -> bool {
        self.checking.is_some()
    }

    pub fn complaints(&self) -> Vec<String> {
        self.checking
            .as_ref()
            .map(|checking| checking.complaints.lock().clone())
            .unwrap_or_default()
    }

    pub fn adapters(&self) -> Result<Vec<Adapter>> {
        Ok(self
            .devices()?
            .into_iter()
            .map(|device| self.adapter(device))
            .collect())
    }

    pub(crate) fn devices(&self) -> Result<Vec<vk::PhysicalDevice>> {
        unsafe { self.raw.enumerate_physical_devices() }.map_err(Op::ListingDevices.failed())
    }

    pub(crate) fn by_preference(&self, wanted: &Wanted) -> Result<Vec<vk::PhysicalDevice>> {
        let mut devices: Vec<(vk::PhysicalDevice, Adapter)> = self
            .devices()?
            .into_iter()
            .map(|device| (device, self.adapter(device)))
            .filter(|(_, adapter)| adapter.can_draw_vibeterm())
            .collect();

        devices.sort_by_key(|(device, adapter)| {
            let is_named = wanted
                .named
                .as_ref()
                .is_some_and(|named| adapter.name.to_lowercase().contains(&named.to_lowercase()));
            let is_the_compositors = wanted
                .compositors
                .is_some_and(|node| self.nodes(*device).contains(&Some(node)));

            (!is_named, !is_the_compositors, adapter.kind.woken_last())
        });

        Ok(devices.into_iter().map(|(device, _)| device).collect())
    }

    fn adapter(&self, device: vk::PhysicalDevice) -> Adapter {
        let said = unsafe { self.raw.get_physical_device_properties(device) };

        Adapter {
            name: said
                .device_name_as_c_str()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            kind: Kind::of(said.device_type),
            version: Version::unpacked(said.api_version),
        }
    }

    fn nodes(&self, device: vk::PhysicalDevice) -> [Option<u64>; 2] {
        let says_nodes = unsafe { self.raw.enumerate_device_extension_properties(device) }
            .unwrap_or_default()
            .iter()
            .any(|offered| offered.extension_name_as_c_str() == Ok(ext::physical_device_drm::NAME));

        if !says_nodes {
            return [None; 2];
        }

        let mut nodes = vk::PhysicalDeviceDrmPropertiesEXT::default();

        let mut said = vk::PhysicalDeviceProperties2::default().push_next(&mut nodes);

        unsafe { self.raw.get_physical_device_properties2(device, &mut said) };

        let numbered = |has: vk::Bool32, major: i64, minor: i64| {
            (has == vk::TRUE).then(|| rustix::fs::makedev(major as u32, minor as u32))
        };

        [
            numbered(nodes.has_render, nodes.render_major, nodes.render_minor),
            numbered(nodes.has_primary, nodes.primary_major, nodes.primary_minor),
        ]
    }

    pub(crate) fn shared(self) -> Arc<Self> {
        Arc::new(self)
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        if let Some(checking) = &self.checking {
            unsafe {
                checking
                    .calls
                    .destroy_debug_utils_messenger(checking.messenger, None);
            }
        }

        unsafe { self.raw.destroy_instance(None) };
    }
}

unsafe extern "system" fn complained(
    _: vk::DebugUtilsMessageSeverityFlagsEXT,
    _: vk::DebugUtilsMessageTypeFlagsEXT,
    said: *const vk::DebugUtilsMessengerCallbackDataEXT<'_>,
    complaints: *mut c_void,
) -> vk::Bool32 {
    let message = unsafe { said.as_ref() }.and_then(|said| unsafe { said.message_as_c_str() });
    let complaints = unsafe { complaints.cast::<Mutex<Vec<String>>>().as_ref() };

    if let (Some(message), Some(complaints)) = (message, complaints) {
        complaints
            .lock()
            .push(message.to_string_lossy().into_owned());
    }

    vk::FALSE
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::{Adapter, Instance, Kind};
    use crate::{Error, Version};

    fn is_required() -> bool {
        env::var_os("VIBETERM_VULKAN_TESTS").is_some_and(|said| said == "required")
    }

    #[test]
    fn a_device_short_of_the_baseline_cannot_draw() {
        let of = |minor| Adapter {
            name: "a card".to_owned(),
            kind: Kind::Discrete,
            version: Version { major: 1, minor },
        };

        assert!(!of(2).can_draw_vibeterm());
        assert!(of(3).can_draw_vibeterm());
        assert!(of(4).can_draw_vibeterm());
    }

    #[test]
    fn every_device_listed_has_a_name() {
        let instance = match Instance::open() {
            Err(Error::LoaderMissing { .. }) if !is_required() => return,
            opened => opened.unwrap(),
        };
        let adapters = instance.adapters().unwrap();

        assert!(!adapters.is_empty() || !is_required());

        for adapter in adapters {
            assert!(!adapter.name.is_empty(), "{adapter:?}");
        }
    }
}
