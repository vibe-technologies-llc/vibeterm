use std::sync::Arc;

use ash::{khr, vk};

use crate::{
    device::Device,
    error::{Error, Op, Result},
    memory::whole,
    surface::{Surface, lost_or},
};

const FORMATS: [vk::Format; 3] = [
    vk::Format::B8G8R8A8_SRGB,
    vk::Format::R8G8B8A8_SRGB,
    vk::Format::A8B8G8R8_SRGB_PACK32,
];
const TO_NEVER_BLOCK_ON: u32 = 4;
const LONGEST_WAIT: u64 = 100_000_000;

pub(crate) struct Taken {
    pub index: u32,
    pub image: vk::Image,
    pub view: vk::ImageView,
    pub finished: vk::Semaphore,
    pub is_stale: bool,
}

pub(crate) enum Acquired {
    Taken(Taken),
    OutOfDate,
    NotInTime,
}

fn without_an_image(result: vk::Result) -> Option<Acquired> {
    match result {
        vk::Result::ERROR_OUT_OF_DATE_KHR => Some(Acquired::OutOfDate),
        vk::Result::TIMEOUT | vk::Result::NOT_READY => Some(Acquired::NotInTime),
        _ => None,
    }
}

pub(crate) struct Swapchain {
    raw: vk::SwapchainKHR,
    calls: khr::swapchain::Device,
    images: Vec<vk::Image>,
    views: Vec<vk::ImageView>,
    finished: Vec<vk::Semaphore>,
    pub extent: vk::Extent2D,
    pub is_see_through: bool,
    device: Arc<Device>,
    _surface: Arc<Surface>,
}

impl Swapchain {
    pub fn format(device: &Device, surface: &Surface) -> Result<vk::SurfaceFormatKHR> {
        let offered = surface.formats(device.physical)?;

        FORMATS
            .iter()
            .find_map(|wanted| {
                offered.iter().find(|offered| {
                    offered.format == *wanted
                        && offered.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
                })
            })
            .copied()
            .ok_or(Error::NoWindowFormat)
    }

    pub fn of(
        device: &Arc<Device>,
        surface: &Arc<Surface>,
        wanted: vk::Extent2D,
        before: Option<&Self>,
    ) -> Result<Self> {
        let format = Self::format(device, surface)?;
        let can = surface.capabilities(device.physical)?;
        let modes = surface.modes(device.physical)?;

        let extent = vk::Extent2D {
            width: wanted.width.clamp(
                can.min_image_extent.width.max(1),
                can.max_image_extent.width,
            ),
            height: wanted.height.clamp(
                can.min_image_extent.height.max(1),
                can.max_image_extent.height,
            ),
        };
        let mode = if modes.contains(&vk::PresentModeKHR::MAILBOX) {
            vk::PresentModeKHR::MAILBOX
        } else {
            vk::PresentModeKHR::FIFO
        };
        let most = if can.max_image_count == 0 {
            u32::MAX
        } else {
            can.max_image_count
        };

        let count = if mode == vk::PresentModeKHR::MAILBOX {
            can.min_image_count.max(TO_NEVER_BLOCK_ON)
        } else {
            can.min_image_count
        }
        .min(most);
        let is_see_through = can
            .supported_composite_alpha
            .contains(vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED);

        let asked = vk::SwapchainCreateInfoKHR::default()
            .surface(surface.raw)
            .min_image_count(count)
            .image_format(format.format)
            .image_color_space(format.color_space)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .pre_transform(can.current_transform)
            .composite_alpha(if is_see_through {
                vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED
            } else {
                vk::CompositeAlphaFlagsKHR::OPAQUE
            })
            .present_mode(mode)
            .clipped(true)
            .old_swapchain(before.map_or(vk::SwapchainKHR::null(), |before| before.raw));

        let calls = khr::swapchain::Device::new(&device.instance.raw, &device.raw);
        let raw = unsafe { calls.create_swapchain(&asked, None) }
            .map_err(lost_or(Op::CreatingTheSwapchain))?;

        let mut swapchain = Self {
            raw,
            calls,
            images: Vec::new(),
            views: Vec::new(),
            finished: Vec::new(),
            extent,
            is_see_through,
            device: Arc::clone(device),
            _surface: Arc::clone(surface),
        };

        swapchain.fill(format.format)?;
        Ok(swapchain)
    }

    fn fill(&mut self, format: vk::Format) -> Result<()> {
        self.images = unsafe { self.calls.get_swapchain_images(self.raw) }
            .map_err(Op::CreatingTheSwapchain.failed())?;

        for image in &self.images {
            let asked = vk::ImageViewCreateInfo::default()
                .image(*image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(format)
                .subresource_range(whole(1, 1));
            let view = unsafe { self.device.raw.create_image_view(&asked, None) }
                .map_err(Op::CreatingTheSwapchain.failed())?;

            self.views.push(view);

            let finished = unsafe {
                self.device
                    .raw
                    .create_semaphore(&vk::SemaphoreCreateInfo::default(), None)
            }
            .map_err(Op::CreatingSynchronization.failed())?;

            self.finished.push(finished);
        }

        Ok(())
    }

    pub fn take(&self, taken: vk::Semaphore) -> Result<Acquired> {
        let acquired = unsafe {
            self.calls
                .acquire_next_image(self.raw, LONGEST_WAIT, taken, vk::Fence::null())
        };

        match acquired {
            Ok((index, is_stale)) => {
                let place = index as usize;

                Ok(Acquired::Taken(Taken {
                    index,
                    image: self.images[place],
                    view: self.views[place],
                    finished: self.finished[place],
                    is_stale,
                }))
            }

            Err(error) => without_an_image(error).ok_or_else(|| lost_or(Op::TakingAnImage)(error)),
        }
    }

    pub fn present(&self, index: u32, finished: vk::Semaphore) -> Result<bool> {
        let swapchains = [self.raw];
        let indices = [index];
        let waited = [finished];

        let asked = vk::PresentInfoKHR::default()
            .wait_semaphores(&waited)
            .swapchains(&swapchains)
            .image_indices(&indices);

        match unsafe { self.calls.queue_present(self.device.queue, &asked) } {
            Ok(is_stale) => Ok(is_stale),
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => Ok(true),
            Err(error) => Err(lost_or(Op::Presenting)(error)),
        }
    }
}

impl Drop for Swapchain {
    fn drop(&mut self) {
        self.device.wait_until_idle();

        for semaphore in &self.finished {
            unsafe { self.device.raw.destroy_semaphore(*semaphore, None) };
        }

        for view in &self.views {
            unsafe { self.device.raw.destroy_image_view(*view, None) };
        }

        unsafe { self.calls.destroy_swapchain(self.raw, None) };
    }
}

#[cfg(test)]
mod tests {
    use ash::vk;

    use super::{Acquired, without_an_image};

    #[test]
    fn waiting_too_long_for_an_image_is_told_apart_from_a_swapchain_out_of_date() {
        let timed_out = without_an_image(vk::Result::TIMEOUT);
        let not_ready = without_an_image(vk::Result::NOT_READY);
        let out_of_date = without_an_image(vk::Result::ERROR_OUT_OF_DATE_KHR);
        let lost = without_an_image(vk::Result::ERROR_DEVICE_LOST);

        assert!(matches!(timed_out, Some(Acquired::NotInTime)));
        assert!(matches!(not_ready, Some(Acquired::NotInTime)));
        assert!(matches!(out_of_date, Some(Acquired::OutOfDate)));
        assert!(lost.is_none());
    }
}
