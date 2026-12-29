use std::ffi::CStr;

use ash::{Entry, vk};

use crate::{
    error::{Error, Op, Result},
    version::{BASELINE, Version},
};

const NAME: &CStr = c"vibeterm";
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
    const fn of(kind: vk::PhysicalDeviceType) -> Self {
        match kind {
            vk::PhysicalDeviceType::DISCRETE_GPU => Self::Discrete,
            vk::PhysicalDeviceType::INTEGRATED_GPU => Self::Integrated,
            vk::PhysicalDeviceType::VIRTUAL_GPU => Self::Virtual,
            vk::PhysicalDeviceType::CPU => Self::Software,
            _ => Self::Other,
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

pub struct Instance {
    raw: ash::Instance,
    _loader: Entry,
}

impl Instance {
    pub fn open() -> Result<Self> {
        let loader = unsafe { Entry::load() }.map_err(|source| Error::LoaderMissing {
            source: Box::new(source),
        })?;
        let offered = unsafe { loader.try_enumerate_instance_version() }
            .map_err(failed(Op::AskingTheLoaderItsVersion))?
            .unwrap_or(BEFORE_VERSIONS_COULD_BE_ASKED);
        let found = Version::unpacked(offered);

        if found < BASELINE {
            return Err(Error::LoaderTooOld {
                found,
                needed: BASELINE,
            });
        }

        let application = vk::ApplicationInfo::default()
            .application_name(NAME)
            .engine_name(NAME)
            .api_version(BASELINE.packed());
        let asked = vk::InstanceCreateInfo::default().application_info(&application);
        let raw = unsafe { loader.create_instance(&asked, None) }
            .map_err(failed(Op::CreatingTheInstance))?;

        Ok(Self {
            raw,
            _loader: loader,
        })
    }

    pub fn adapters(&self) -> Result<Vec<Adapter>> {
        let devices =
            unsafe { self.raw.enumerate_physical_devices() }.map_err(failed(Op::ListingDevices))?;

        Ok(devices
            .into_iter()
            .map(|device| {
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
            })
            .collect())
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        unsafe { self.raw.destroy_instance(None) };
    }
}

fn failed(op: Op) -> impl FnOnce(vk::Result) -> Error {
    move |source| Error::Vulkan { op, source }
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
