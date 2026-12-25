use render_api::wgpu::{
    BindGroupDescriptor, BindGroupEntry, BindingResource, Color, ColorTargetState,
    CommandEncoderDescriptor, Device, FragmentState, LoadOp, MultisampleState, Operations,
    PipelineCompilationOptions, PrimitiveState, Queue, RenderPassColorAttachment,
    RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor, StoreOp, TextureFormat,
    TextureView, VertexState, include_wgsl,
};

/// Copies images of the engine to textures that hold the colors as a screen expects them.
pub struct Presenter {
    pipeline: RenderPipeline,
}

impl Presenter {
    /// Prepares the copies.
    ///
    /// # Arguments
    ///
    /// * `device` - The card.
    /// * `format` - Format of the targets. It must store the colors as they are written: one whose name ends in `Srgb` would convert them a second time.
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        let shader = device.create_shader_module(include_wgsl!("present.wgsl"));
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("present"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: None,
                compilation_options: PipelineCompilationOptions::default(),
                targets: &[Some(ColorTargetState::from(format))],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { pipeline }
    }

    /// Shows an image, stretched if the target has another size.
    ///
    /// # Arguments
    ///
    /// * `device` - The card that has both.
    /// * `queue` - Where to send the copy.
    /// * `image` - The colors, as linear light.
    /// * `target` - Where to draw. It is replaced.
    pub fn copy(&self, device: &Device, queue: &Queue, image: &TextureView, target: &TextureView) {
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("present"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(image),
            }],
        });
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("present"),
            color_attachments: &[Some(RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })],
            ..RenderPassDescriptor::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        queue.submit([encoder.finish()]);
    }
}
