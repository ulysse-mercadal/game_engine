//! What the passes have in common.

use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, BlendState, Buffer, BufferBindingType,
    ColorTargetState, ColorWrites, Device, FragmentState, PipelineLayoutDescriptor,
    RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor, ShaderModuleDescriptor,
    ShaderSource, ShaderStages, TextureFormat, TextureSampleType, TextureView,
    TextureViewDimension, VertexState,
};
use render_api::{
    CreateContext, Format, InputKind, InputPort, NodeKind, Output, OutputPort, PassContext,
    PortResource, PrepareContext, RenderError, RenderNode, Size, TextureDesc, TextureKind,
    TextureWrite,
};

/// Of the image that the passes draw over.
pub const COLOR: &str = "color";

/// A kind of node without settings.
pub struct Kind {
    id: &'static str,
    create: fn() -> Box<dyn RenderNode>,
}

impl Kind {
    pub fn new<N: RenderNode + Default + 'static>(id: &'static str) -> Self {
        Self {
            id,
            create: || Box::new(N::default()),
        }
    }
}

impl NodeKind for Kind {
    fn id(&self) -> &str {
        self.id
    }

    fn create(&self, _: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        Ok((self.create)())
    }
}

pub fn texture_input(name: &str, kind: TextureKind) -> InputPort {
    InputPort {
        name: name.to_owned(),
        kind: InputKind::Texture(kind),
        optional: false,
    }
}

/// A texture as large as the image.
pub fn texture_output(name: &str, format: TextureFormat) -> OutputPort {
    OutputPort {
        name: name.to_owned(),
        content: Output::Texture(TextureDesc {
            format: Format::Exact(format),
            size: Size::Viewport { scale: 1.0 },
            write: TextureWrite::Attachment,
        }),
    }
}

/// The image, drawn over in place.
pub fn color_output() -> OutputPort {
    OutputPort {
        name: COLOR.to_owned(),
        content: Output::Updated {
            input: COLOR.to_owned(),
            write: TextureWrite::Attachment,
        },
    }
}

pub fn input_view<'a>(context: &PassContext<'a>, name: &str) -> &'a TextureView {
    match context.input(name) {
        Some(PortResource::Texture { view, .. }) => view,
        _ => panic!("nothing is linked to `{name}`"),
    }
}

/// The view, for the shaders of meshes.
pub fn view_entry(binding: u32) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::VERTEX_FRAGMENT,
        ty: BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

pub fn texture_entry(binding: u32, sample_type: TextureSampleType) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty: BindingType::Texture {
            sample_type,
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

/// A buffer or a texture, in the order of the bindings.
pub enum Resource<'a> {
    Buffer(&'a Buffer),
    Texture(&'a TextureView),
}

pub fn bind(
    device: &Device,
    label: &str,
    layout: &BindGroupLayout,
    resources: &[Resource],
) -> BindGroup {
    let entries = (0..).zip(resources);
    let entries = entries.map(|(binding, resource)| BindGroupEntry {
        binding,
        resource: match resource {
            Resource::Buffer(buffer) => buffer.as_entire_binding(),
            Resource::Texture(view) => BindingResource::TextureView(view),
        },
    });
    device.create_bind_group(&BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries.collect::<Vec<_>>(),
    })
}

/// A pass that draws over the whole image.
pub struct ScreenPass {
    pub layout: BindGroupLayout,
    pub pipeline: RenderPipeline,
}

impl ScreenPass {
    /// `shader` has the functions `vertex` and `fragment`.
    pub fn new(
        context: &PrepareContext,
        label: &str,
        shader: &str,
        entries: &[BindGroupLayoutEntry],
    ) -> Result<Self, RenderError> {
        let format = context.output(COLOR).and_then(|port| port.texture());
        let format = format.ok_or_else(|| RenderError::new("there is no image to draw over"))?;
        let device = context.device;
        let label = Some(label);
        let module = device.create_shader_module(ShaderModuleDescriptor {
            label,
            source: ShaderSource::Wgsl(shader.into()),
        });
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor { label, entries });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let target = ColorTargetState {
            format,
            blend: Some(BlendState::ALPHA_BLENDING),
            write_mask: ColorWrites::COLOR,
        };
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(target)],
            }),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self { layout, pipeline })
    }

    pub fn draw(&self, context: &mut PassContext, label: &str, resources: &[Resource]) {
        let group = bind(context.device, label, &self.layout, resources);
        let color = context.updated(COLOR);
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(color)],
            ..RenderPassDescriptor::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}
