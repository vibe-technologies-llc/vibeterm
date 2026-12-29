use std::{ptr::NonNull, slice, sync::Arc};

use ash::vk;

use crate::{
    device::Device,
    error::{Op, Result},
    quad::Quad,
};

const WRITTEN_BY_US: vk::MemoryPropertyFlags = vk::MemoryPropertyFlags::from_raw(
    vk::MemoryPropertyFlags::HOST_VISIBLE.as_raw()
        | vk::MemoryPropertyFlags::HOST_COHERENT.as_raw(),
);
const CLOSE_TO_THE_GPU: vk::MemoryPropertyFlags = vk::MemoryPropertyFlags::from_raw(
    WRITTEN_BY_US.as_raw() | vk::MemoryPropertyFlags::DEVICE_LOCAL.as_raw(),
);
const READ_BY_US: vk::MemoryPropertyFlags = vk::MemoryPropertyFlags::from_raw(
    WRITTEN_BY_US.as_raw() | vk::MemoryPropertyFlags::HOST_CACHED.as_raw(),
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum For {
    Quads,
    Sending,
    Reading,
}

pub(crate) struct Mapped {
    pub raw: vk::Buffer,
    memory: vk::DeviceMemory,
    at: NonNull<u8>,
    pub length: usize,
    device: Arc<Device>,
}

unsafe impl Send for Mapped {}

impl Mapped {
    pub fn of(device: &Arc<Device>, length: usize, purpose: For) -> Result<Self> {
        let usage = match purpose {
            For::Quads => vk::BufferUsageFlags::STORAGE_BUFFER,
            For::Sending => vk::BufferUsageFlags::TRANSFER_SRC,
            For::Reading => vk::BufferUsageFlags::TRANSFER_DST,
        };
        let wanted = match purpose {
            For::Quads => [CLOSE_TO_THE_GPU, WRITTEN_BY_US],
            For::Sending => [WRITTEN_BY_US; 2],
            For::Reading => [READ_BY_US, WRITTEN_BY_US],
        };
        let asked = vk::BufferCreateInfo::default()
            .size(length as u64)
            .usage(usage);

        let raw = unsafe { device.raw.create_buffer(&asked, None) }
            .map_err(Op::CreatingABuffer.failed())?;
        let needs = unsafe { device.raw.get_buffer_memory_requirements(raw) };

        let backed = device.allocated(needs, &wanted).and_then(|memory| {
            unsafe { device.raw.bind_buffer_memory(raw, memory, 0) }
                .and_then(|()| unsafe {
                    device
                        .raw
                        .map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
                })
                .and_then(|at| {
                    NonNull::new(at.cast::<u8>()).ok_or(vk::Result::ERROR_MEMORY_MAP_FAILED)
                })
                .map(|at| (memory, at))
                .map_err(|error| {
                    unsafe { device.raw.free_memory(memory, None) };
                    Op::CreatingABuffer.failed()(error)
                })
        });

        match backed {
            Ok((memory, at)) => {
                if matches!(purpose, For::Quads) {
                    unsafe { at.as_ptr().write_bytes(0, length) };
                }

                Ok(Self {
                    raw,
                    memory,
                    at,
                    length,
                    device: Arc::clone(device),
                })
            }

            Err(error) => {
                unsafe { device.raw.destroy_buffer(raw, None) };
                Err(error)
            }
        }
    }

    pub fn bytes(&self) -> &[u8] {
        unsafe { slice::from_raw_parts(self.at.as_ptr(), self.length) }
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe { slice::from_raw_parts_mut(self.at.as_ptr(), self.length) }
    }

    pub fn quads_mut(&mut self) -> &mut [Quad] {
        let count = self.length / size_of::<Quad>();

        unsafe { slice::from_raw_parts_mut(self.at.as_ptr().cast(), count) }
    }
}

impl Drop for Mapped {
    fn drop(&mut self) {
        unsafe {
            self.device.raw.destroy_buffer(self.raw, None);
            self.device.raw.free_memory(self.memory, None);
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Shape {
    pub format: vk::Format,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    pub levels: u32,
    pub is_layered: bool,
    pub usage: vk::ImageUsageFlags,
}

pub(crate) struct Image {
    pub raw: vk::Image,
    pub view: vk::ImageView,
    memory: vk::DeviceMemory,
    pub shape: Shape,
    device: Arc<Device>,
}

impl Image {
    pub fn of(device: &Arc<Device>, shape: Shape) -> Result<Self> {
        let asked = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(shape.format)
            .extent(vk::Extent3D {
                width: shape.width,
                height: shape.height,
                depth: 1,
            })
            .mip_levels(shape.levels)
            .array_layers(shape.layers)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(shape.usage);

        let raw = unsafe { device.raw.create_image(&asked, None) }
            .map_err(Op::CreatingAPicture.failed())?;
        let needs = unsafe { device.raw.get_image_memory_requirements(raw) };

        let backed = device
            .allocated(
                needs,
                &[
                    vk::MemoryPropertyFlags::DEVICE_LOCAL,
                    vk::MemoryPropertyFlags::empty(),
                ],
            )
            .and_then(|memory| {
                unsafe { device.raw.bind_image_memory(raw, memory, 0) }
                    .and_then(|()| view_of(device, raw, shape))
                    .map(|view| (memory, view))
                    .map_err(|error| {
                        unsafe { device.raw.free_memory(memory, None) };
                        Op::CreatingAPicture.failed()(error)
                    })
            });

        match backed {
            Ok((memory, view)) => Ok(Self {
                raw,
                view,
                memory,
                shape,
                device: Arc::clone(device),
            }),

            Err(error) => {
                unsafe { device.raw.destroy_image(raw, None) };
                Err(error)
            }
        }
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        unsafe {
            self.device.raw.destroy_image_view(self.view, None);
            self.device.raw.destroy_image(self.raw, None);
            self.device.raw.free_memory(self.memory, None);
        }
    }
}

pub(crate) fn whole(levels: u32, layers: u32) -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: levels,
        base_array_layer: 0,
        layer_count: layers,
    }
}

fn view_of(
    device: &Device,
    image: vk::Image,
    shape: Shape,
) -> ash::prelude::VkResult<vk::ImageView> {
    let asked = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(if shape.is_layered {
            vk::ImageViewType::TYPE_2D_ARRAY
        } else {
            vk::ImageViewType::TYPE_2D
        })
        .format(shape.format)
        .subresource_range(whole(shape.levels, shape.layers));

    unsafe { device.raw.create_image_view(&asked, None) }
}
