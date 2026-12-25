use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, Device, FragmentState,
    PipelineLayoutDescriptor, RenderPass, RenderPipeline, RenderPipelineDescriptor, ShaderStages,
    TextureFormat, TextureSampleType, TextureView, TextureViewDimension, VertexState, include_wgsl,
};

/// Copies an image, for a pass that draws over it.
pub struct CopyImage {
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
}

impl CopyImage {
    /// Prepares the copy.
    ///
    /// # Arguments
    ///
    /// * `device` - The graphics card.
    /// * `format` - The one of the image where it goes.
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        let shader = device.create_shader_module(include_wgsl!("copy.wgsl"));
        let label = Some("copy of an image");
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label,
            entries: &[BindGroupLayoutEntry {
                binding: 0,
                visibility: ShaderStages::FRAGMENT,
                ty: BindingType::Texture {
                    sample_type: TextureSampleType::Float { filterable: false },
                    view_dimension: TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self { layout, pipeline }
    }

    /// What [`draw`](Self::draw) needs.
    ///
    /// # Arguments
    ///
    /// * `device` - The graphics card.
    /// * `image` - What to copy, as large as the image where it goes.
    pub fn bind(&self, device: &Device, image: &TextureView) -> BindGroup {
        device.create_bind_group(&BindGroupDescriptor {
            label: Some("copy of an image"),
            layout: &self.layout,
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(image),
            }],
        })
    }

    /// Covers the image of a pass. Its group 0 is then another one.
    ///
    /// # Arguments
    ///
    /// * `pass` - Where to draw.
    /// * `image` - Comes from [`bind`](Self::bind).
    pub fn draw(&self, pass: &mut RenderPass, image: &BindGroup) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, image, &[]);
        pass.draw(0..3, 0..1);
    }
}
