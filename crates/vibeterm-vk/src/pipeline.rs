use std::{io::Cursor, sync::Arc};

use ash::vk;

use crate::{
    device::Device,
    error::{Op, Result},
    memory::{Image, Mapped},
    quad::Look,
};

const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/quads.spv"));
const MOST_PICTURES: u32 = 1024;
const SEEN_BY_BOTH: vk::ShaderStageFlags = vk::ShaderStageFlags::from_raw(
    vk::ShaderStageFlags::VERTEX.as_raw() | vk::ShaderStageFlags::FRAGMENT.as_raw(),
);

pub(crate) struct Pipeline {
    pub raw: vk::Pipeline,
    pub layout: vk::PipelineLayout,
    shared_layout: vk::DescriptorSetLayout,
    picture_layout: vk::DescriptorSetLayout,
    pool: vk::DescriptorPool,
    sampler: vk::Sampler,
    pub shared: vk::DescriptorSet,
    device: Arc<Device>,
}

impl Pipeline {
    pub fn of(device: &Arc<Device>, format: vk::Format) -> Result<Self> {
        let mut pipeline = Self {
            raw: vk::Pipeline::null(),
            layout: vk::PipelineLayout::null(),
            shared_layout: vk::DescriptorSetLayout::null(),
            picture_layout: vk::DescriptorSetLayout::null(),
            pool: vk::DescriptorPool::null(),
            sampler: vk::Sampler::null(),
            shared: vk::DescriptorSet::null(),
            device: Arc::clone(device),
        };

        pipeline
            .lay_out()
            .map_err(Op::CreatingThePipeline.failed())?;
        pipeline
            .build(format)
            .map_err(Op::CreatingThePipeline.failed())?;

        Ok(pipeline)
    }

    fn lay_out(&mut self) -> ash::prelude::VkResult<()> {
        let raw = &self.device.raw;
        let binding = |binding: u32, kind: vk::DescriptorType| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding)
                .descriptor_type(kind)
                .descriptor_count(1)
                .stage_flags(SEEN_BY_BOTH)
        };

        let shared = [
            binding(0, vk::DescriptorType::STORAGE_BUFFER),
            binding(1, vk::DescriptorType::SAMPLED_IMAGE),
            binding(2, vk::DescriptorType::SAMPLED_IMAGE),
        ];
        let picture = [binding(0, vk::DescriptorType::COMBINED_IMAGE_SAMPLER)];

        self.shared_layout = unsafe {
            raw.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&shared),
                None,
            )
        }?;
        self.picture_layout = unsafe {
            raw.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&picture),
                None,
            )
        }?;

        let sets = [self.shared_layout, self.picture_layout];
        let constants = [vk::PushConstantRange {
            stage_flags: SEEN_BY_BOTH,
            offset: 0,
            size: size_of::<Look>() as u32,
        }];

        let asked = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&sets)
            .push_constant_ranges(&constants);

        self.layout = unsafe { raw.create_pipeline_layout(&asked, None) }?;

        let sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::STORAGE_BUFFER,
                descriptor_count: 1,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLED_IMAGE,
                descriptor_count: 2,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::COMBINED_IMAGE_SAMPLER,
                descriptor_count: MOST_PICTURES,
            },
        ];
        let asked = vk::DescriptorPoolCreateInfo::default()
            .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
            .max_sets(1 + MOST_PICTURES)
            .pool_sizes(&sizes);

        self.pool = unsafe { raw.create_descriptor_pool(&asked, None) }?;
        self.shared = self.set_of(self.shared_layout)?;

        let asked = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .max_lod(vk::LOD_CLAMP_NONE);

        self.sampler = unsafe { raw.create_sampler(&asked, None) }?;
        Ok(())
    }

    fn build(&mut self, format: vk::Format) -> ash::prelude::VkResult<()> {
        let raw = &self.device.raw;
        let code = ash::util::read_spv(&mut Cursor::new(SPIRV))
            .map_err(|_| vk::Result::ERROR_INITIALIZATION_FAILED)?;

        let module = unsafe {
            raw.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None)
        }?;

        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(module)
                .name(c"quad_corner"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(module)
                .name(c"quad_pixel"),
        ];
        let vertices = vk::PipelineVertexInputStateCreateInfo::default();
        let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .line_width(1.0);
        let samples = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let blended = [vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::ONE)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .alpha_blend_op(vk::BlendOp::ADD)
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blended);
        let dynamic = vk::PipelineDynamicStateCreateInfo::default()
            .dynamic_states(&[vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR]);
        let formats = [format];
        let mut rendering =
            vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&formats);

        let asked = vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertices)
            .input_assembly_state(&assembly)
            .viewport_state(&viewport)
            .rasterization_state(&raster)
            .multisample_state(&samples)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic)
            .layout(self.layout)
            .push_next(&mut rendering);

        let built =
            unsafe { raw.create_graphics_pipelines(vk::PipelineCache::null(), &[asked], None) };

        unsafe { raw.destroy_shader_module(module, None) };

        self.raw = built.map_err(|(_, error)| error)?[0];
        Ok(())
    }

    fn set_of(&self, layout: vk::DescriptorSetLayout) -> ash::prelude::VkResult<vk::DescriptorSet> {
        let layouts = [layout];
        let asked = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(self.pool)
            .set_layouts(&layouts);

        unsafe { self.device.raw.allocate_descriptor_sets(&asked) }.map(|sets| sets[0])
    }

    pub fn read_quads_from(&self, quads: &Mapped) {
        let buffer = [vk::DescriptorBufferInfo {
            buffer: quads.raw,
            offset: 0,
            range: vk::WHOLE_SIZE,
        }];
        let write = vk::WriteDescriptorSet::default()
            .dst_set(self.shared)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .buffer_info(&buffer);

        unsafe { self.device.raw.update_descriptor_sets(&[write], &[]) };
    }

    pub fn read_sheet_from(&self, binding: u32, sheet: &Image) {
        let image = [vk::DescriptorImageInfo {
            sampler: vk::Sampler::null(),
            image_view: sheet.view,
            image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        }];
        let write = vk::WriteDescriptorSet::default()
            .dst_set(self.shared)
            .dst_binding(binding)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .image_info(&image);

        unsafe { self.device.raw.update_descriptor_sets(&[write], &[]) };
    }

    pub fn picture_set(&self, picture: &Image) -> Result<vk::DescriptorSet> {
        let set = self
            .set_of(self.picture_layout)
            .map_err(Op::CreatingAPicture.failed())?;
        let image = [vk::DescriptorImageInfo {
            sampler: self.sampler,
            image_view: picture.view,
            image_layout: vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        }];

        let write = vk::WriteDescriptorSet::default()
            .dst_set(set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .image_info(&image);

        unsafe { self.device.raw.update_descriptor_sets(&[write], &[]) };
        Ok(set)
    }

    pub fn drop_picture_set(&self, set: vk::DescriptorSet) {
        let _ = unsafe { self.device.raw.free_descriptor_sets(self.pool, &[set]) };
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        let raw = &self.device.raw;

        unsafe {
            raw.destroy_pipeline(self.raw, None);
            raw.destroy_sampler(self.sampler, None);
            raw.destroy_descriptor_pool(self.pool, None);
            raw.destroy_pipeline_layout(self.layout, None);
            raw.destroy_descriptor_set_layout(self.shared_layout, None);
            raw.destroy_descriptor_set_layout(self.picture_layout, None);
        }
    }
}
