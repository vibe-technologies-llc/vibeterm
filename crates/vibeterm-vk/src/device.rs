use std::{ffi::CStr, sync::Arc};

use ash::{khr, vk};

use crate::{
    error::{Error, Op, Result},
    instance::{Adapter, Instance, Kind, Wanted},
    surface::Surface,
    version::Version,
};

pub(crate) struct Device {
    pub raw: ash::Device,
    pub physical: vk::PhysicalDevice,
    pub queue: vk::Queue,
    pub family: u32,
    memory: vk::PhysicalDeviceMemoryProperties,
    pub instance: Arc<Instance>,
}

impl Device {
    pub fn open(
        instance: &Arc<Instance>,
        surface: Option<&Surface>,
        wanted: &Wanted,
    ) -> Result<Arc<Self>> {
        for physical in instance.by_preference(wanted)? {
            let Some(family) = suitable_family(instance, physical, surface) else {
                continue;
            };

            return Self::created(instance, physical, family, surface.is_some()).map(Arc::new);
        }

        Err(Error::NoDevice)
    }

    pub fn longest_side_of_an_image(&self) -> u32 {
        let said = unsafe {
            self.instance
                .raw
                .get_physical_device_properties(self.physical)
        };

        said.limits.max_image_dimension2_d
    }

    fn created(
        instance: &Arc<Instance>,
        physical: vk::PhysicalDevice,
        family: u32,
        presents: bool,
    ) -> Result<Self> {
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&[1.0])];
        let extensions: Vec<_> = presents
            .then_some(khr::swapchain::NAME)
            .into_iter()
            .map(CStr::as_ptr)
            .collect();
        let mut features = vk::PhysicalDeviceVulkan13Features::default()
            .dynamic_rendering(true)
            .synchronization2(true);

        let asked = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&extensions)
            .push_next(&mut features);

        let raw = unsafe { instance.raw.create_device(physical, &asked, None) }
            .map_err(Op::CreatingTheDevice.failed())?;
        let queue = unsafe { raw.get_device_queue(family, 0) };
        let memory = unsafe { instance.raw.get_physical_device_memory_properties(physical) };

        Ok(Self {
            raw,
            physical,
            queue,
            family,
            memory,
            instance: Arc::clone(instance),
        })
    }

    pub fn adapter(&self) -> Adapter {
        let said = unsafe {
            self.instance
                .raw
                .get_physical_device_properties(self.physical)
        };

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

    pub fn allocated(
        &self,
        needs: vk::MemoryRequirements,
        wanted: &[vk::MemoryPropertyFlags],
    ) -> Result<vk::DeviceMemory> {
        let types = self.memory.memory_types_as_slice();
        let suited = wanted
            .iter()
            .find_map(|wanted| {
                (0..).zip(types).find(|(index, kind)| {
                    needs.memory_type_bits & 1 << index != 0
                        && kind.property_flags.contains(*wanted)
                })
            })
            .ok_or(Error::NoMemoryType)?;
        let asked = vk::MemoryAllocateInfo::default()
            .allocation_size(needs.size)
            .memory_type_index(suited.0);

        unsafe { self.raw.allocate_memory(&asked, None) }.map_err(Op::Allocating.failed())
    }

    pub fn wait_until_idle(&self) {
        let _ = unsafe { self.raw.device_wait_idle() };
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.wait_until_idle();
        unsafe { self.raw.destroy_device(None) };
    }
}

fn suitable_family(
    instance: &Instance,
    physical: vk::PhysicalDevice,
    surface: Option<&Surface>,
) -> Option<u32> {
    let families = unsafe {
        instance
            .raw
            .get_physical_device_queue_family_properties(physical)
    };

    if surface.is_some() {
        let presents = unsafe { instance.raw.enumerate_device_extension_properties(physical) }
            .unwrap_or_default()
            .iter()
            .any(|offered| offered.extension_name_as_c_str() == Ok(khr::swapchain::NAME));

        if !presents {
            return None;
        }
    }

    (0..)
        .zip(&families)
        .find(|(family, said)| {
            said.queue_flags.contains(vk::QueueFlags::GRAPHICS)
                && surface.is_none_or(|surface| surface.is_shown_by(physical, *family))
        })
        .map(|(family, _)| family)
}
