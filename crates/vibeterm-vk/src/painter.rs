use std::{collections::BTreeMap, sync::Arc};

use ash::vk;
use wayland_client::{Connection, protocol::wl_surface::WlSurface};

#[cfg(feature = "faults")]
use crate::error::Fault;
use crate::{
    device::Device,
    error::{Op, Result},
    instance::{Adapter, Instance, Wanted},
    memory::{For, Image, Mapped, Shape, whole},
    pipeline::Pipeline,
    quad::{Batch, Clip, Look, PictureId, Quad},
    srgb,
    surface::Surface,
    swapchain::{Acquired, Swapchain},
};

const CORNERS: u32 = 6;
const FEWEST_QUADS: usize = 4096;
const MOST_KEPT_STAGED: usize = 8 << 20;
const OFFSCREEN_FORMAT: vk::Format = vk::Format::R8G8B8A8_SRGB;
const FULLY_CLEAR: vk::ClearValue = vk::ClearValue {
    color: vk::ClearColorValue { float32: [0.0; 4] },
};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Sheet {
    Coverage,
    Coloured,
}

impl Sheet {
    pub const fn side(self) -> u32 {
        match self {
            Self::Coverage => 2048,
            Self::Coloured => 1024,
        }
    }

    pub const fn pages(self) -> u32 {
        match self {
            Self::Coverage => 2,
            Self::Coloured => 4,
        }
    }

    const fn format(self) -> vk::Format {
        match self {
            Self::Coverage => vk::Format::R8_UNORM,
            Self::Coloured => vk::Format::R8G8B8A8_SRGB,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Texels<'a> {
    Coverage(&'a [u8]),
    LinearPremultipliedSrgb(&'a [u8]),
}

impl<'a> Texels<'a> {
    pub const fn sheet(self) -> Sheet {
        match self {
            Self::Coverage(_) => Sheet::Coverage,
            Self::LinearPremultipliedSrgb(_) => Sheet::Coloured,
        }
    }

    const fn bytes(self) -> &'a [u8] {
        match self {
            Self::Coverage(bytes) | Self::LinearPremultipliedSrgb(bytes) => bytes,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patch {
    pub page: u32,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Painted {
    Shown,
    ShownButStale,
    NotShown,
    NotInTime,
}

#[derive(Clone, Copy)]
struct Copy {
    into: vk::Image,
    is_a_picture: Option<Shape>,
    region: vk::BufferImageCopy,
}

struct Held {
    image: Image,
    set: vk::DescriptorSet,
}

enum Target {
    Window {
        surface: Arc<Surface>,
        swapchain: Option<Swapchain>,
        extent: vk::Extent2D,
        is_see_through: bool,
    },
    Offscreen {
        image: Image,
        read: Mapped,
    },
}

pub struct Painter {
    pictures: BTreeMap<PictureId, Held>,
    target: Target,
    pipeline: Pipeline,
    quads: Mapped,
    coverage: Image,
    coloured: Image,
    sending: Option<Mapped>,
    staged: Vec<u8>,
    copies: Vec<Copy>,
    next_picture: u64,
    are_sheets_new: bool,
    is_in_flight: bool,
    commands: vk::CommandBuffer,
    pool: vk::CommandPool,
    nothing: vk::CommandBuffer,
    pool_of_nothing: vk::CommandPool,
    drawn: vk::Fence,
    taken: vk::Semaphore,
    #[cfg(feature = "faults")]
    fault: Option<(Op, Fault)>,
    device: Arc<Device>,
}

pub struct Primed {
    pipeline: Pipeline,
    surface: Arc<Surface>,
    device: Arc<Device>,
}

impl Primed {
    pub fn for_a_window(
        instance: Instance,
        connection: &Connection,
        surface: &WlSurface,
        wanted: &Wanted,
    ) -> Result<Self> {
        let instance = instance.shared();
        let surface = Arc::new(Surface::of(&instance, connection, surface)?);

        let device = Device::open(&instance, Some(&surface), wanted)?;
        let format = Swapchain::format(&device, &surface)?;

        Ok(Self {
            pipeline: Pipeline::of(&device, format.format)?,
            surface,
            device,
        })
    }
}

impl Painter {
    pub fn on_a_window(primed: Primed, size: (u32, u32)) -> Result<Self> {
        let Primed {
            pipeline,
            surface,
            device,
        } = primed;

        let swapchain = Swapchain::of(&device, &surface, extent(size), None)?;
        let target = Target::Window {
            surface,
            extent: swapchain.extent,
            is_see_through: swapchain.is_see_through,
            swapchain: Some(swapchain),
        };

        Self::of(device, target, pipeline)
    }

    pub fn off_screen(instance: Instance, size: (u32, u32), wanted: &Wanted) -> Result<Self> {
        let device = Device::open(&instance.shared(), None, wanted)?;
        let target = offscreen(&device, extent(size))?;

        let pipeline = Pipeline::of(&device, OFFSCREEN_FORMAT)?;

        Self::of(device, target, pipeline)
    }

    fn of(device: Arc<Device>, target: Target, pipeline: Pipeline) -> Result<Self> {
        let quads = Mapped::of(&device, FEWEST_QUADS * size_of::<Quad>(), For::Quads)?;
        let coverage = sheet(&device, Sheet::Coverage)?;
        let coloured = sheet(&device, Sheet::Coloured)?;

        pipeline.read_quads_from(&quads);
        pipeline.read_sheet_from(1, &coverage);
        pipeline.read_sheet_from(2, &coloured);

        let mut painter = Self {
            pictures: BTreeMap::new(),
            target,
            pipeline,
            quads,
            coverage,
            coloured,
            sending: None,
            staged: Vec::new(),
            copies: Vec::new(),
            next_picture: 0,
            are_sheets_new: true,
            is_in_flight: false,
            commands: vk::CommandBuffer::null(),
            pool: vk::CommandPool::null(),
            nothing: vk::CommandBuffer::null(),
            pool_of_nothing: vk::CommandPool::null(),
            drawn: vk::Fence::null(),
            taken: vk::Semaphore::null(),
            #[cfg(feature = "faults")]
            fault: None,
            device,
        };

        painter
            .synchronize()
            .map_err(Op::CreatingSynchronization.failed())?;
        painter.add_picture((1, 1), &[0; 4])?;
        Ok(painter)
    }

    fn synchronize(&mut self) -> ash::prelude::VkResult<()> {
        let raw = &self.device.raw;
        let asked = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::TRANSIENT)
            .queue_family_index(self.device.family);

        self.pool = unsafe { raw.create_command_pool(&asked, None) }?;

        let asked = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);

        self.commands = unsafe { raw.allocate_command_buffers(&asked) }?[0];
        self.drawn = unsafe { raw.create_fence(&vk::FenceCreateInfo::default(), None) }?;
        self.taken = unsafe { raw.create_semaphore(&vk::SemaphoreCreateInfo::default(), None) }?;
        self.record_nothing()
    }

    fn record_nothing(&mut self) -> ash::prelude::VkResult<()> {
        let raw = &self.device.raw;
        let asked = vk::CommandPoolCreateInfo::default().queue_family_index(self.device.family);

        self.pool_of_nothing = unsafe { raw.create_command_pool(&asked, None) }?;

        let asked = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.pool_of_nothing)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);

        self.nothing = unsafe { raw.allocate_command_buffers(&asked) }?[0];

        unsafe {
            raw.begin_command_buffer(
                self.nothing,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::SIMULTANEOUS_USE),
            )
        }?;
        unsafe { raw.end_command_buffer(self.nothing) }
    }

    pub fn rouse(&mut self) -> Result<()> {
        let commands = [vk::CommandBufferSubmitInfo::default().command_buffer(self.nothing)];
        let submitted = [vk::SubmitInfo2::default().command_buffer_infos(&commands)];

        unsafe {
            self.device
                .raw
                .queue_submit2(self.device.queue, &submitted, vk::Fence::null())
        }
        .map_err(Op::Submitting.failed())
    }

    pub fn adapter(&self) -> Adapter {
        self.device.adapter()
    }

    pub fn complaints(&self) -> Vec<String> {
        self.device.instance.complaints()
    }

    pub fn is_checked(&self) -> bool {
        self.device.instance.is_checked()
    }

    #[cfg(feature = "faults")]
    pub fn fail_next(&mut self, op: Op, fault: Fault) {
        self.fault = Some((op, fault));
    }

    pub fn size(&self) -> (u32, u32) {
        match &self.target {
            Target::Window { extent, .. } => (extent.width, extent.height),
            Target::Offscreen { image, .. } => (image.shape.width, image.shape.height),
        }
    }

    pub fn is_see_through(&self) -> bool {
        match &self.target {
            Target::Window { is_see_through, .. } => *is_see_through,
            Target::Offscreen { .. } => true,
        }
    }

    pub fn resize(&mut self, size: (u32, u32)) -> Result<()> {
        self.wait()?;

        match &mut self.target {
            Target::Window {
                surface,
                swapchain,
                extent: current,
                is_see_through,
            } => {
                #[cfg(feature = "faults")]
                if let Err(error) = take_fault(&mut self.fault, Op::CreatingTheSwapchain) {
                    *swapchain = None;
                    return Err(error);
                }

                match Swapchain::of(&self.device, surface, extent(size), swapchain.as_ref()) {
                    Ok(made) => {
                        *current = made.extent;
                        *is_see_through = made.is_see_through;
                        *swapchain = Some(made);
                    }

                    Err(error) => {
                        *swapchain = None;
                        return Err(error);
                    }
                }
            }

            Target::Offscreen { .. } => {
                #[cfg(feature = "faults")]
                {
                    take_fault(&mut self.fault, Op::CreatingTheSwapchain)?;
                    take_fault(&mut self.fault, Op::CreatingAPicture)?;
                    take_fault(&mut self.fault, Op::CreatingABuffer)?;
                    take_fault(&mut self.fault, Op::Allocating)?;
                }

                self.target = offscreen(&self.device, extent(size))?;
            }
        }

        Ok(())
    }

    pub fn wait(&mut self) -> Result<()> {
        if !self.is_in_flight {
            return Ok(());
        }

        #[cfg(feature = "faults")]
        take_fault(&mut self.fault, Op::Waiting)?;

        unsafe {
            self.device
                .raw
                .wait_for_fences(&[self.drawn], true, u64::MAX)
        }
        .map_err(Op::Waiting.failed())?;
        unsafe { self.device.raw.reset_fences(&[self.drawn]) }.map_err(Op::Waiting.failed())?;

        self.is_in_flight = false;
        Ok(())
    }

    pub fn quads(&mut self, at_least: usize) -> Result<&mut [Quad]> {
        self.wait()?;

        if self.quads.length < at_least * size_of::<Quad>() {
            #[cfg(feature = "faults")]
            {
                take_fault(&mut self.fault, Op::CreatingABuffer)?;
                take_fault(&mut self.fault, Op::Allocating)?;
            }

            let count = at_least.next_power_of_two();

            self.quads = Mapped::of(&self.device, count * size_of::<Quad>(), For::Quads)?;
            self.pipeline.read_quads_from(&self.quads);
        }

        Ok(self.quads.quads_mut())
    }

    pub fn room_for_quads(&self) -> usize {
        self.quads.length / size_of::<Quad>()
    }

    pub fn put(&mut self, patch: Patch, texels: Texels<'_>) {
        let sheet = texels.sheet();
        let pixels = texels.bytes();
        let bytes_a_pixel = match sheet {
            Sheet::Coverage => 1,
            Sheet::Coloured => 4,
        };
        let side = sheet.side();

        let fits = patch.width > 0
            && patch.height > 0
            && patch.page < sheet.pages()
            && patch.x + patch.width <= side
            && patch.y + patch.height <= side
            && pixels.len() == (patch.width * patch.height * bytes_a_pixel) as usize;

        if !fits {
            return;
        }

        let into = match sheet {
            Sheet::Coverage => self.coverage.raw,
            Sheet::Coloured => self.coloured.raw,
        };

        self.stage(pixels, into, None, |offset| {
            region(
                offset,
                patch.page,
                (patch.x, patch.y),
                (patch.width, patch.height),
            )
        });
    }

    pub fn forget_what_was_put(&mut self, sheet: Sheet, page: u32) {
        let into = match sheet {
            Sheet::Coverage => self.coverage.raw,
            Sheet::Coloured => self.coloured.raw,
        };

        self.copies.retain(|copy| {
            copy.into != into || copy.region.image_subresource.base_array_layer != page
        });
    }

    pub fn add_picture(
        &mut self,
        size: (u32, u32),
        straight_srgb: &[u8],
    ) -> Result<Option<PictureId>> {
        let (width, height) = size;

        let is_whole = straight_srgb.len() as u64 == u64::from(width) * u64::from(height) * 4;

        if !is_whole || width == 0 || height == 0 {
            return Ok(None);
        }

        if width.max(height) > self.device.longest_side_of_an_image() {
            return Ok(None);
        }

        self.wait()?;

        #[cfg(feature = "faults")]
        {
            take_fault(&mut self.fault, Op::CreatingAPicture)?;
            take_fault(&mut self.fault, Op::Allocating)?;
        }

        let image = Image::of(
            &self.device,
            Shape {
                format: vk::Format::R8G8B8A8_SRGB,
                width,
                height,
                layers: 1,
                levels: width.max(height).ilog2() + 1,
                is_layered: false,
                usage: vk::ImageUsageFlags::SAMPLED
                    | vk::ImageUsageFlags::TRANSFER_SRC
                    | vk::ImageUsageFlags::TRANSFER_DST,
            },
        )?;
        let set = self.pipeline.picture_set(&image)?;
        let id = PictureId(self.next_picture);

        self.next_picture += 1;

        if srgb::needs_premultiplying(straight_srgb) {
            self.stage_straight_srgb(straight_srgb, image.raw, Some(image.shape), |offset| {
                region(offset, 0, (0, 0), size)
            });
        } else {
            self.stage(straight_srgb, image.raw, Some(image.shape), |offset| {
                region(offset, 0, (0, 0), size)
            });
        }

        self.pictures.insert(id, Held { image, set });

        Ok(Some(id))
    }

    pub fn drop_picture(&mut self, id: PictureId) -> Result<()> {
        self.wait()?;

        if let Some(held) = self.pictures.remove(&id) {
            self.copies.retain(|copy| copy.into != held.image.raw);
            self.pipeline.drop_picture_set(held.set);
        }

        Ok(())
    }

    fn stage(
        &mut self,
        pixels: &[u8],
        into: vk::Image,
        is_a_picture: Option<Shape>,
        region: impl FnOnce(u64) -> vk::BufferImageCopy,
    ) {
        let offset = self.staged.len().next_multiple_of(4);

        self.staged.resize(offset, 0);
        self.staged.extend_from_slice(pixels);
        self.copies.push(Copy {
            into,
            is_a_picture,
            region: region(offset as u64),
        });
    }

    fn stage_straight_srgb(
        &mut self,
        straight_srgb: &[u8],
        into: vk::Image,
        is_a_picture: Option<Shape>,
        region: impl FnOnce(u64) -> vk::BufferImageCopy,
    ) {
        let offset = self.staged.len().next_multiple_of(4);
        let end = offset + straight_srgb.len();

        self.staged.resize(end, 0);
        srgb::premultiply_straight_into(straight_srgb, &mut self.staged[offset..end]);
        self.copies.push(Copy {
            into,
            is_a_picture,
            region: region(offset as u64),
        });
    }

    pub fn paint(&mut self, look: &Look, batches: &[Batch]) -> Result<Painted> {
        self.wait()?;

        if matches!(
            self.target,
            Target::Window {
                swapchain: None,
                ..
            }
        ) {
            return Ok(Painted::NotShown);
        }

        self.send_what_is_staged()?;

        #[cfg(feature = "faults")]
        take_fault(&mut self.fault, Op::TakingAnImage)?;

        let taken = match &self.target {
            Target::Window {
                swapchain: Some(swapchain),
                ..
            } => match swapchain.take(self.taken)? {
                Acquired::Taken(taken) => Some(taken),
                Acquired::OutOfDate => return Ok(Painted::NotShown),
                Acquired::NotInTime => return Ok(Painted::NotInTime),
            },
            Target::Window {
                swapchain: None, ..
            } => return Ok(Painted::NotShown),
            Target::Offscreen { .. } => None,
        };

        let (image, view, extent) = match (&self.target, &taken) {
            (Target::Window { extent, .. }, Some(taken)) => (taken.image, taken.view, *extent),
            (Target::Offscreen { image, .. }, _) => (
                image.raw,
                image.view,
                vk::Extent2D {
                    width: image.shape.width,
                    height: image.shape.height,
                },
            ),
            (Target::Window { .. }, None) => return Ok(Painted::NotShown),
        };

        #[cfg(feature = "faults")]
        take_fault(&mut self.fault, Op::Recording)?;

        self.record(look, batches, image, view, extent)
            .map_err(Op::Recording.failed())?;

        let waited = taken.as_ref().map(|_| {
            vk::SemaphoreSubmitInfo::default()
                .semaphore(self.taken)
                .stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
        });
        let signalled = taken.as_ref().map(|taken| {
            vk::SemaphoreSubmitInfo::default()
                .semaphore(taken.finished)
                .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
        });
        let commands = [vk::CommandBufferSubmitInfo::default().command_buffer(self.commands)];

        let submitted = [vk::SubmitInfo2::default()
            .command_buffer_infos(&commands)
            .wait_semaphore_infos(waited.as_slice())
            .signal_semaphore_infos(signalled.as_slice())];

        #[cfg(feature = "faults")]
        take_fault(&mut self.fault, Op::Submitting)?;

        unsafe {
            self.device
                .raw
                .queue_submit2(self.device.queue, &submitted, self.drawn)
        }
        .map_err(Op::Submitting.failed())?;

        self.is_in_flight = true;
        self.are_sheets_new = false;
        self.staged.clear();
        self.staged.shrink_to(MOST_KEPT_STAGED);
        self.copies.clear();

        #[cfg(feature = "faults")]
        take_fault(&mut self.fault, Op::Presenting)?;

        match (&self.target, taken) {
            (
                Target::Window {
                    swapchain: Some(swapchain),
                    ..
                },
                Some(taken),
            ) => {
                let is_stale = swapchain.present(taken.index, taken.finished)?;

                Ok(if is_stale || taken.is_stale {
                    Painted::ShownButStale
                } else {
                    Painted::Shown
                })
            }

            _ => Ok(Painted::Shown),
        }
    }

    pub fn read_back(&mut self) -> Result<Vec<u8>> {
        self.wait()?;

        Ok(match &self.target {
            Target::Window { .. } => Vec::new(),
            Target::Offscreen { read, .. } => read.bytes().to_vec(),
        })
    }

    fn send_what_is_staged(&mut self) -> Result<()> {
        if self.staged.is_empty() {
            return Ok(());
        }

        let room = self.sending.as_ref().map_or(0, |sending| sending.length);
        let needed = self.staged.len().next_power_of_two();

        if room < self.staged.len() || room > needed * 64 {
            #[cfg(feature = "faults")]
            {
                take_fault(&mut self.fault, Op::CreatingABuffer)?;
                take_fault(&mut self.fault, Op::Allocating)?;
            }

            self.sending = Some(Mapped::of(&self.device, needed, For::Sending)?);
        }

        if let Some(sending) = &mut self.sending {
            sending.bytes_mut()[..self.staged.len()].copy_from_slice(&self.staged);
        }

        Ok(())
    }

    fn record(
        &self,
        look: &Look,
        batches: &[Batch],
        image: vk::Image,
        view: vk::ImageView,
        extent: vk::Extent2D,
    ) -> ash::prelude::VkResult<()> {
        let raw = &self.device.raw;
        let commands = self.commands;

        unsafe { raw.reset_command_pool(self.pool, vk::CommandPoolResetFlags::empty()) }?;
        unsafe {
            raw.begin_command_buffer(
                commands,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
        }?;

        self.record_copies();
        self.turn(&[turned(
            image,
            whole(1, 1),
            Turn {
                from: vk::ImageLayout::UNDEFINED,
                to: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
                after: vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                written: vk::AccessFlags2::NONE,
                before: vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
                read: vk::AccessFlags2::COLOR_ATTACHMENT_WRITE
                    | vk::AccessFlags2::COLOR_ATTACHMENT_READ,
            },
        )]);

        let area = vk::Rect2D {
            offset: vk::Offset2D::default(),
            extent,
        };
        let attachments = [vk::RenderingAttachmentInfo::default()
            .image_view(view)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(FULLY_CLEAR)];

        let rendering = vk::RenderingInfo::default()
            .render_area(area)
            .layer_count(1)
            .color_attachments(&attachments);

        unsafe { raw.cmd_begin_rendering(commands, &rendering) };
        self.record_batches(look, batches, area);
        unsafe { raw.cmd_end_rendering(commands) };

        self.record_the_end(image, extent);

        unsafe { raw.end_command_buffer(commands) }
    }

    fn record_batches(&self, look: &Look, batches: &[Batch], area: vk::Rect2D) {
        let raw = &self.device.raw;
        let commands = self.commands;
        let viewport = [vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: area.extent.width as f32,
            height: area.extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        }];
        let room = self.room_for_quads() as u32;

        unsafe {
            raw.cmd_bind_pipeline(commands, vk::PipelineBindPoint::GRAPHICS, self.pipeline.raw);
            raw.cmd_set_viewport(commands, 0, &viewport);
            raw.cmd_bind_descriptor_sets(
                commands,
                vk::PipelineBindPoint::GRAPHICS,
                self.pipeline.layout,
                0,
                &[self.pipeline.shared],
                &[],
            );
        }

        let mut has_a_picture = false;
        let mut moved = None;

        for batch in batches {
            let first = batch.quads.start.min(room);
            let count = batch.quads.end.min(room).saturating_sub(first);
            let clip = batch.clip.map_or(area, |clip| clipped(clip, area.extent));

            if count == 0 || clip.extent.width == 0 || clip.extent.height == 0 {
                continue;
            }

            if moved != Some(batch.moved) {
                moved = Some(batch.moved);

                let look = Look {
                    moved: batch.moved,
                    ..*look
                };

                unsafe {
                    raw.cmd_push_constants(
                        commands,
                        self.pipeline.layout,
                        vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                        0,
                        &look.bytes(),
                    );
                }
            }

            let set = match batch.picture {
                Some(id) => match self.pictures.get(&id) {
                    Some(held) => Some(held.set),
                    None => continue,
                },
                None if has_a_picture => None,
                None => self.pictures.values().next().map(|held| held.set),
            };

            if let Some(set) = set {
                has_a_picture = true;
                unsafe {
                    raw.cmd_bind_descriptor_sets(
                        commands,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.pipeline.layout,
                        1,
                        &[set],
                        &[],
                    );
                }
            }

            unsafe {
                raw.cmd_set_scissor(commands, 0, &[clip]);
                raw.cmd_draw(commands, CORNERS, count, 0, first);
            }
        }
    }

    fn record_copies(&self) {
        let is_new = self.are_sheets_new;
        let sheets = [&self.coverage, &self.coloured];
        let into_sheets = |sheet: &Image| self.copies.iter().any(|copy| copy.into == sheet.raw);
        let pictures = self
            .copies
            .iter()
            .filter_map(|copy| copy.is_a_picture.map(|shape| (copy.into, shape)));

        let mut before: Vec<_> = sheets
            .iter()
            .filter(|sheet| is_new || into_sheets(sheet))
            .map(|sheet| {
                turned(
                    sheet.raw,
                    whole(1, sheet.shape.layers),
                    Turn::to_be_written(if is_new {
                        vk::ImageLayout::UNDEFINED
                    } else {
                        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
                    }),
                )
            })
            .collect();

        before.extend(pictures.clone().map(|(image, shape)| {
            turned(
                image,
                whole(shape.levels, 1),
                Turn::to_be_written(vk::ImageLayout::UNDEFINED),
            )
        }));

        if before.is_empty() {
            return;
        }

        self.turn(&before);

        if let Some(sending) = &self.sending {
            for copy in &self.copies {
                unsafe {
                    self.device.raw.cmd_copy_buffer_to_image(
                        self.commands,
                        sending.raw,
                        copy.into,
                        vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                        &[copy.region],
                    );
                }
            }
        }

        let after: Vec<_> = sheets
            .iter()
            .filter(|sheet| is_new || into_sheets(sheet))
            .map(|sheet| {
                turned(
                    sheet.raw,
                    whole(1, sheet.shape.layers),
                    Turn::to_be_read(vk::ImageLayout::TRANSFER_DST_OPTIMAL),
                )
            })
            .collect();

        self.turn(&after);

        for (image, shape) in pictures {
            self.record_smaller_levels(image, shape);
        }
    }

    fn record_smaller_levels(&self, image: vk::Image, shape: Shape) {
        let level = |level: u32| vk::ImageSubresourceRange {
            base_mip_level: level,
            ..whole(1, 1)
        };
        let side = |length: u32, level: u32| (length >> level).max(1) as i32;
        let corner = |level: u32| vk::Offset3D {
            x: side(shape.width, level),
            y: side(shape.height, level),
            z: 1,
        };
        let layers = |level: u32| vk::ImageSubresourceLayers {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            mip_level: level,
            base_array_layer: 0,
            layer_count: 1,
        };

        for smaller in 1..shape.levels {
            let larger = smaller - 1;

            self.turn(&[turned(
                image,
                level(larger),
                Turn {
                    from: vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    to: vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    after: vk::PipelineStageFlags2::ALL_TRANSFER,
                    written: vk::AccessFlags2::TRANSFER_WRITE,
                    before: vk::PipelineStageFlags2::ALL_TRANSFER,
                    read: vk::AccessFlags2::TRANSFER_READ,
                },
            )]);

            let blit = vk::ImageBlit {
                src_subresource: layers(larger),
                src_offsets: [vk::Offset3D::default(), corner(larger)],
                dst_subresource: layers(smaller),
                dst_offsets: [vk::Offset3D::default(), corner(smaller)],
            };

            unsafe {
                self.device.raw.cmd_blit_image(
                    self.commands,
                    image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &[blit],
                    vk::Filter::LINEAR,
                );
            }
        }

        let read = vk::ImageSubresourceRange {
            level_count: shape.levels - 1,
            ..whole(1, 1)
        };
        let mut turns = vec![turned(
            image,
            level(shape.levels - 1),
            Turn::to_be_read(vk::ImageLayout::TRANSFER_DST_OPTIMAL),
        )];

        if shape.levels > 1 {
            turns.push(turned(
                image,
                read,
                Turn::to_be_read(vk::ImageLayout::TRANSFER_SRC_OPTIMAL),
            ));
        }

        self.turn(&turns);
    }

    fn record_the_end(&self, image: vk::Image, extent: vk::Extent2D) {
        let drawn = Turn {
            from: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
            to: vk::ImageLayout::PRESENT_SRC_KHR,
            after: vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT,
            written: vk::AccessFlags2::COLOR_ATTACHMENT_WRITE,
            before: vk::PipelineStageFlags2::NONE,
            read: vk::AccessFlags2::NONE,
        };

        match &self.target {
            Target::Window { .. } => self.turn(&[turned(image, whole(1, 1), drawn)]),

            Target::Offscreen { read, .. } => {
                self.turn(&[turned(
                    image,
                    whole(1, 1),
                    Turn {
                        to: vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                        before: vk::PipelineStageFlags2::ALL_TRANSFER,
                        read: vk::AccessFlags2::TRANSFER_READ,
                        ..drawn
                    },
                )]);

                let copied = [region(0, 0, (0, 0), (extent.width, extent.height))];
                let for_us = [vk::MemoryBarrier2::default()
                    .src_stage_mask(vk::PipelineStageFlags2::ALL_TRANSFER)
                    .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                    .dst_stage_mask(vk::PipelineStageFlags2::HOST)
                    .dst_access_mask(vk::AccessFlags2::HOST_READ)];

                unsafe {
                    self.device.raw.cmd_copy_image_to_buffer(
                        self.commands,
                        image,
                        vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                        read.raw,
                        &copied,
                    );
                    self.device.raw.cmd_pipeline_barrier2(
                        self.commands,
                        &vk::DependencyInfo::default().memory_barriers(&for_us),
                    );
                }
            }
        }
    }

    fn turn(&self, barriers: &[vk::ImageMemoryBarrier2<'_>]) {
        if barriers.is_empty() {
            return;
        }

        unsafe {
            self.device.raw.cmd_pipeline_barrier2(
                self.commands,
                &vk::DependencyInfo::default().image_memory_barriers(barriers),
            );
        }
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        let raw = &self.device.raw;

        self.device.wait_until_idle();
        unsafe {
            raw.destroy_command_pool(self.pool, None);
            raw.destroy_command_pool(self.pool_of_nothing, None);
            raw.destroy_fence(self.drawn, None);
            raw.destroy_semaphore(self.taken, None);
        }
    }
}

#[derive(Clone, Copy)]
struct Turn {
    from: vk::ImageLayout,
    to: vk::ImageLayout,
    after: vk::PipelineStageFlags2,
    written: vk::AccessFlags2,
    before: vk::PipelineStageFlags2,
    read: vk::AccessFlags2,
}

impl Turn {
    fn to_be_written(from: vk::ImageLayout) -> Self {
        Self {
            from,
            to: vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            after: vk::PipelineStageFlags2::FRAGMENT_SHADER,
            written: vk::AccessFlags2::NONE,
            before: vk::PipelineStageFlags2::ALL_TRANSFER,
            read: vk::AccessFlags2::TRANSFER_WRITE,
        }
    }

    fn to_be_read(from: vk::ImageLayout) -> Self {
        Self {
            from,
            to: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            after: vk::PipelineStageFlags2::ALL_TRANSFER,
            written: vk::AccessFlags2::TRANSFER_WRITE,
            before: vk::PipelineStageFlags2::FRAGMENT_SHADER,
            read: vk::AccessFlags2::SHADER_SAMPLED_READ,
        }
    }
}

fn turned(
    image: vk::Image,
    range: vk::ImageSubresourceRange,
    turn: Turn,
) -> vk::ImageMemoryBarrier2<'static> {
    vk::ImageMemoryBarrier2::default()
        .image(image)
        .subresource_range(range)
        .old_layout(turn.from)
        .new_layout(turn.to)
        .src_stage_mask(turn.after)
        .src_access_mask(turn.written)
        .dst_stage_mask(turn.before)
        .dst_access_mask(turn.read)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
}

fn region(offset: u64, layer: u32, at: (u32, u32), size: (u32, u32)) -> vk::BufferImageCopy {
    vk::BufferImageCopy {
        buffer_offset: offset,
        buffer_row_length: 0,
        buffer_image_height: 0,
        image_subresource: vk::ImageSubresourceLayers {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            mip_level: 0,
            base_array_layer: layer,
            layer_count: 1,
        },
        image_offset: vk::Offset3D {
            x: at.0 as i32,
            y: at.1 as i32,
            z: 0,
        },
        image_extent: vk::Extent3D {
            width: size.0,
            height: size.1,
            depth: 1,
        },
    }
}

fn clipped(clip: Clip, within: vk::Extent2D) -> vk::Rect2D {
    let place = |at: i64, most: u32| at.clamp(0, i64::from(most)) as u32;
    let left = place(clip.x.into(), within.width);
    let top = place(clip.y.into(), within.height);
    let right = place(i64::from(clip.x) + i64::from(clip.width), within.width);
    let bottom = place(i64::from(clip.y) + i64::from(clip.height), within.height);

    vk::Rect2D {
        offset: vk::Offset2D {
            x: left as i32,
            y: top as i32,
        },
        extent: vk::Extent2D {
            width: right - left,
            height: bottom - top,
        },
    }
}

fn extent((width, height): (u32, u32)) -> vk::Extent2D {
    vk::Extent2D {
        width: width.max(1),
        height: height.max(1),
    }
}

#[cfg(feature = "faults")]
fn take_fault(fault: &mut Option<(Op, Fault)>, op: Op) -> Result<()> {
    if let Some((armed, kind)) = *fault
        && armed == op
    {
        *fault = None;
        return Err(kind.error(op));
    }

    Ok(())
}

fn sheet(device: &Arc<Device>, sheet: Sheet) -> Result<Image> {
    Image::of(
        device,
        Shape {
            format: sheet.format(),
            width: sheet.side(),
            height: sheet.side(),
            layers: sheet.pages(),
            levels: 1,
            is_layered: true,
            usage: vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
        },
    )
}

fn offscreen(device: &Arc<Device>, extent: vk::Extent2D) -> Result<Target> {
    let image = Image::of(
        device,
        Shape {
            format: OFFSCREEN_FORMAT,
            width: extent.width,
            height: extent.height,
            layers: 1,
            levels: 1,
            is_layered: false,
            usage: vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
        },
    )?;
    let length = extent.width as usize * extent.height as usize * 4;

    Ok(Target::Offscreen {
        image,
        read: Mapped::of(device, length, For::Reading)?,
    })
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::{Painter, Patch, Sheet, Texels};
    use crate::{Batch, Clip, Error, Instance, Look, Paint, Quad, Wanted};

    const SIDE: u32 = 16;
    const WHITE: [u8; 4] = [255; 4];

    fn painter() -> Option<Painter> {
        let is_required =
            env::var_os("VIBETERM_VULKAN_TESTS").is_some_and(|said| said == "required");
        let wanted = Wanted {
            named: Some("llvmpipe".to_owned()),
            ..Wanted::default()
        };
        let opened = Instance::open_checked()
            .and_then(|instance| Painter::off_screen(instance, (SIDE, SIDE), &wanted));

        match opened {
            Err(Error::LoaderMissing { .. } | Error::NoDevice) if !is_required => None,
            opened => Some(opened.unwrap()),
        }
    }

    fn painted(painter: &mut Painter, quads: &[Quad], batches: &[Batch]) -> Vec<[u8; 4]> {
        let look = Look {
            screen: [SIDE as f32; 2],
            window_at: [0.0; 2],
            window_size: [SIDE as f32; 2],
            radius: 0.0,
            cell_width: 8.0,
            moved: [0.0; 2],
        };

        painter.quads(quads.len()).unwrap()[..quads.len()].copy_from_slice(quads);
        painter.paint(&look, batches).unwrap();

        let pixels = painter
            .read_back()
            .unwrap()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|pixel| [pixel[0], pixel[1], pixel[2], pixel[3]])
            .collect();

        assert_eq!(painter.complaints(), Vec::<String>::new());
        pixels
    }

    fn at(pixels: &[[u8; 4]], x: u32, y: u32) -> [u8; 4] {
        pixels[(y * SIDE + x) as usize]
    }

    fn all(count: u32) -> Batch {
        Batch {
            quads: 0..count,
            picture: None,
            clip: None,
            moved: [0.0; 2],
        }
    }

    #[test]
    fn a_colour_comes_out_as_it_went_in_and_only_where_it_was_drawn() {
        let Some(mut painter) = painter() else {
            return;
        };
        let mauve = [0xc4, 0xa7, 0xe7, 255];
        let quad = Quad {
            at: [4.0, 4.0],
            size: [8.0, 8.0],
            colour: mauve,
            ..Quad::default()
        };
        let clipped = Batch {
            clip: Some(Clip {
                x: -4,
                y: 0,
                width: 12,
                height: 100,
            }),
            ..all(1)
        };

        let pixels = painted(&mut painter, &[quad], &[clipped]);

        assert_eq!(at(&pixels, 4, 4), mauve);
        assert_eq!(at(&pixels, 7, 11), mauve);
        assert_eq!(at(&pixels, 8, 8), [0; 4]);
        assert_eq!(at(&pixels, 3, 4), [0; 4]);
    }

    #[test]
    fn what_is_moved_is_drawn_elsewhere_and_what_follows_where_it_is() {
        let Some(mut painter) = painter() else {
            return;
        };
        let quad = Quad {
            at: [1.0, 1.0],
            size: [2.0, 2.0],
            colour: WHITE,
            ..Quad::default()
        };
        let batches = [
            Batch {
                moved: [6.0, 3.0],
                ..all(1)
            },
            Batch {
                quads: 1..2,
                ..all(1)
            },
        ];

        let pixels = painted(&mut painter, &[quad, quad], &batches);

        assert_eq!(at(&pixels, 7, 4), WHITE);
        assert_eq!(at(&pixels, 1, 1), WHITE);
        assert_eq!(at(&pixels, 4, 4), [0; 4]);
    }

    #[test]
    fn a_glyph_is_drawn_texel_for_pixel_from_its_page() {
        let Some(mut painter) = painter() else {
            return;
        };
        let patch = |page| Patch {
            page,
            x: 5,
            y: 7,
            width: 2,
            height: 1,
        };
        let quad = |paint, at: [f32; 2]| Quad {
            at,
            size: [2.0, 1.0],
            from: [5.0, 7.0, 1.0, 0.0],
            colour: WHITE,
            paint,
            ..Quad::default()
        };

        painter.put(patch(1), Texels::Coverage(&[255, 0]));
        painter.put(
            patch(1),
            Texels::LinearPremultipliedSrgb(&[255, 0, 0, 255, 0, 0, 255, 255]),
        );

        let quads = [
            quad(Paint::Coverage, [1.0, 1.0]),
            quad(Paint::Coloured, [1.0, 3.0]),
        ];
        let pixels = painted(&mut painter, &quads, &[all(2)]);

        assert_eq!(at(&pixels, 1, 1), WHITE);
        assert_eq!(at(&pixels, 2, 1), [0; 4]);
        assert_eq!(at(&pixels, 1, 3), [255, 0, 0, 255]);
        assert_eq!(at(&pixels, 2, 3), [0, 0, 255, 255]);
    }

    #[test]
    fn what_was_put_on_a_page_that_is_emptied_is_not_copied_there() {
        let Some(mut painter) = painter() else {
            return;
        };
        let patch = |page, x| Patch {
            page,
            x,
            y: 7,
            width: 2,
            height: 1,
        };
        let quad = |page: u8, at: [f32; 2]| Quad {
            at,
            size: [4.0, 1.0],
            from: [5.0, 7.0, f32::from(page), 0.0],
            colour: WHITE,
            paint: Paint::Coverage,
            ..Quad::default()
        };

        let before = painter.copies.len();

        painter.put(patch(0, 5), Texels::Coverage(&[255, 255]));
        painter.put(patch(1, 5), Texels::Coverage(&[255, 255]));
        painter.put(patch(1, 7), Texels::Coverage(&[255, 255]));
        painter.forget_what_was_put(Sheet::Coverage, 1);
        painter.put(patch(1, 5), Texels::Coverage(&[0, 255]));

        assert_eq!(painter.copies.len(), before + 2);

        let quads = [quad(0, [1.0, 1.0]), quad(1, [1.0, 3.0])];
        let pixels = painted(&mut painter, &quads, &[all(2)]);

        assert_eq!(at(&pixels, 1, 1), WHITE);
        assert_eq!(
            [1, 2, 3].map(|x| at(&pixels, x, 3)),
            [[0; 4], WHITE, [0; 4]]
        );
    }

    #[test]
    fn a_device_roused_again_and_again_draws_as_ever() {
        let Some(mut painter) = painter() else {
            return;
        };
        let quad = Quad {
            size: [SIDE as f32; 2],
            colour: WHITE,
            ..Quad::default()
        };

        for _ in 0..3 {
            painter.rouse().unwrap();
            painter.rouse().unwrap();

            let pixels = painted(&mut painter, &[quad], &[all(1)]);

            assert_eq!(at(&pixels, 8, 8), WHITE);
        }
    }

    #[test]
    fn a_picture_is_drawn_until_it_is_dropped() {
        let Some(mut painter) = painter() else {
            return;
        };
        let green = [0, 200, 0, 255];
        let rgba: Vec<u8> = green.repeat(30 * 20);

        let id = painter.add_picture((30, 20), &rgba).unwrap().unwrap();
        let quad = Quad {
            size: [SIDE as f32; 2],
            from: [0.0, 0.0, 1.0, 1.0],
            colour: WHITE,
            paint: Paint::Picture,
            ..Quad::default()
        };
        let batch = Batch {
            picture: Some(id),
            ..all(1)
        };

        let pixels = painted(&mut painter, &[quad], std::slice::from_ref(&batch));

        assert_eq!(at(&pixels, 8, 8), green);

        painter.drop_picture(id).unwrap();

        let pixels = painted(&mut painter, &[quad], &[batch]);

        assert_eq!(at(&pixels, 8, 8), [0; 4]);
        assert_eq!(painter.add_picture((30, 20), &[0; 8]).unwrap(), None);
    }

    #[test]
    fn more_quads_than_there_is_room_for_make_room() {
        let Some(mut painter) = painter() else {
            return;
        };
        let count = painter.room_for_quads() + 1;
        let mut quads = vec![Quad::NOTHING; count];

        quads[count - 1] = Quad {
            size: [2.0, 2.0],
            colour: WHITE,
            ..Quad::default()
        };

        let pixels = painted(&mut painter, &quads, &[all(count as u32)]);

        assert_eq!(at(&pixels, 1, 1), WHITE);

        painter.resize((40, 30)).unwrap();

        assert_eq!(painter.size(), (40, 30));
        assert_eq!(painter.read_back().unwrap().len(), 40 * 30 * 4);
    }

    #[test]
    fn a_picture_keeps_its_quad_opacity_and_the_windows_corners() {
        let Some(mut painter) = painter() else {
            return;
        };
        let id = painter.add_picture((1, 1), &WHITE).unwrap().unwrap();
        let quad = Quad {
            size: [SIDE as f32; 2],
            from: [0.0, 0.0, 1.0, 1.0],
            colour: [255, 255, 255, 128],
            paint: Paint::Picture,
            ..Quad::default()
        };
        let look = Look {
            screen: [SIDE as f32; 2],
            window_at: [0.0; 2],
            window_size: [SIDE as f32; 2],
            radius: 6.0,
            cell_width: 8.0,
            moved: [0.0; 2],
        };
        let batch = Batch {
            picture: Some(id),
            ..all(1)
        };

        painter.quads(1).unwrap()[0] = quad;
        painter.paint(&look, &[batch]).unwrap();

        let pixels: Vec<[u8; 4]> = painter.read_back().unwrap().as_chunks::<4>().0.to_vec();

        assert_eq!(painter.complaints(), Vec::<String>::new());
        assert_eq!(at(&pixels, 0, 0), [0; 4]);
        assert!(at(&pixels, 8, 8)[0].abs_diff(188) <= 1);
        assert_eq!(at(&pixels, 8, 8)[3], 128);
    }

    #[test]
    fn a_coloured_glyph_blends_once_and_keeps_quad_opacity_and_corners() {
        let Some(mut painter) = painter() else {
            return;
        };
        let half_white = [188, 188, 188, 128];

        painter.put(
            Patch {
                page: 0,
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            },
            Texels::LinearPremultipliedSrgb(&half_white),
        );

        let ground = Quad {
            at: [0.0, 0.0],
            size: [8.0, 16.0],
            colour: WHITE,
            ..Quad::default()
        };
        let over_white = Quad {
            at: [4.0, 4.0],
            size: [1.0, 1.0],
            from: [0.0, 0.0, 0.0, 0.0],
            colour: WHITE,
            paint: Paint::Coloured,
            ..Quad::default()
        };
        let over_clear = Quad {
            at: [10.0, 4.0],
            colour: WHITE,
            ..over_white
        };
        let faded = Quad {
            at: [10.0, 8.0],
            colour: [255, 255, 255, 128],
            ..over_white
        };
        let in_corner = Quad {
            at: [0.0, 0.0],
            colour: WHITE,
            ..over_white
        };
        let look = Look {
            screen: [SIDE as f32; 2],
            window_at: [0.0; 2],
            window_size: [SIDE as f32; 2],
            radius: 6.0,
            cell_width: 8.0,
            moved: [0.0; 2],
        };

        let quads = [ground, over_white, over_clear, faded, in_corner];

        painter.quads(quads.len()).unwrap()[..quads.len()].copy_from_slice(&quads);
        painter.paint(&look, &[all(quads.len() as u32)]).unwrap();

        let pixels: Vec<[u8; 4]> = painter.read_back().unwrap().as_chunks::<4>().0.to_vec();

        assert_eq!(painter.complaints(), Vec::<String>::new());
        assert_eq!(at(&pixels, 4, 4), WHITE);
        assert_eq!(at(&pixels, 10, 4), half_white);
        assert!(at(&pixels, 10, 8)[0].abs_diff(137) <= 2);
        assert!(at(&pixels, 10, 8)[3].abs_diff(64) <= 1);
        assert_eq!(at(&pixels, 0, 0), [0; 4]);
    }
}
