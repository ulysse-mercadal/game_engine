use engine_api::ecs::Resource;
use render_api::wgpu::{
    BindGroupDescriptor, BindGroupEntry, BindingResource, Color, CommandEncoder,
    CommandEncoderDescriptor, Device, FilterMode, FragmentState, LoadOp, Operations, Queue,
    RenderPassColorAttachment, RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor,
    Sampler, SamplerDescriptor, ShaderModule, StoreOp, Texture, TextureFormat, TextureView,
    TextureViewDescriptor, VertexState, include_wgsl,
};

/// Draws the smaller versions of images, each one half the size of the one before.
#[derive(Resource)]
#[resource(id = "scene.mipmapper")]
pub struct Mipmapper {
    color: RenderPipeline,
    number: RenderPipeline,
    sampler: Sampler,
}

impl Mipmapper {
    pub fn new(device: &Device) -> Self {
        let shader = device.create_shader_module(include_wgsl!("mipmap.wgsl"));
        Self {
            color: create_pipeline(device, &shader, TextureFormat::Rgba8UnormSrgb),
            number: create_pipeline(device, &shader, TextureFormat::Rgba8Unorm),
            sampler: device.create_sampler(&SamplerDescriptor {
                label: Some("mipmap"),
                mag_filter: FilterMode::Linear,
                min_filter: FilterMode::Linear,
                ..SamplerDescriptor::default()
            }),
        }
    }

    pub fn fill(&self, device: &Device, queue: &Queue, texture: &Texture) {
        let levels = (0..texture.mip_level_count()).map(|level| {
            texture.create_view(&TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..TextureViewDescriptor::default()
            })
        });
        let levels: Vec<_> = levels.collect();
        let pipeline = if texture.format().is_srgb() {
            &self.color
        } else {
            &self.number
        };
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        for pair in levels.windows(2) {
            self.shrink(device, &mut encoder, pipeline, &pair[0], &pair[1]);
        }
        queue.submit([encoder.finish()]);
    }

    fn shrink(
        &self,
        device: &Device,
        encoder: &mut CommandEncoder,
        pipeline: &RenderPipeline,
        from: &TextureView,
        to: &TextureView,
    ) {
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("mipmap"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(from),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let target = RenderPassColorAttachment {
            view: to,
            depth_slice: None,
            resolve_target: None,
            ops: Operations {
                load: LoadOp::Clear(Color::TRANSPARENT),
                store: StoreOp::Store,
            },
        };
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("mipmap"),
            color_attachments: &[Some(target)],
            ..RenderPassDescriptor::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn create_pipeline(
    device: &Device,
    shader: &ShaderModule,
    format: TextureFormat,
) -> RenderPipeline {
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("mipmap"),
        layout: None,
        vertex: VertexState {
            module: shader,
            entry_point: None,
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(FragmentState {
            module: shader,
            entry_point: None,
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}
