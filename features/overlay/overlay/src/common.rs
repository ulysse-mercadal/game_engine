//! What the passes have in common.

use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, Buffer, Color, Device, FragmentState,
    PipelineLayoutDescriptor, RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor,
    ShaderModuleDescriptor, ShaderSource, ShaderStages, TextureSampleType, TextureView,
    TextureViewDimension, VertexState,
};
use render_api::{
    CreateContext, Format, InputKind, InputPort, NodeKind, Output, OutputPort, PassContext,
    PortResource, PrepareContext, RenderError, RenderNode, Size, TextureDesc, TextureKind,
    TextureWrite,
};
use serde::Deserialize;

/// Of the image that the passes draw over.
pub const COLOR: &str = "color";

/// A kind of node without settings.
pub struct Kind {
    id: &'static str,
    create: fn() -> Box<dyn RenderNode>,
}

impl Kind {
    /// A kind of node, made with its default.
    ///
    /// # Arguments
    ///
    /// * `id` - Name of the kind in pipelines.
    pub fn new<N: RenderNode + Default + 'static>(id: &'static str) -> Self {
        Self {
            id,
            create: || Box::new(N::default()),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoSettings {}

impl NodeKind for Kind {
    fn id(&self) -> &str {
        self.id
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let NoSettings {} = context.settings()?;
        Ok((self.create)())
    }
}

/// An input that must be linked to a texture.
///
/// # Arguments
///
/// * `name` - Name of the input.
/// * `kind` - What the shader reads in it.
pub fn texture_input(name: &str, kind: TextureKind) -> InputPort {
    InputPort {
        name: name.to_owned(),
        kind: InputKind::Texture(kind),
        optional: false,
    }
}

/// Another image like the one below. That one stays as it was: the next frame may need it.
pub fn color_output() -> OutputPort {
    OutputPort {
        name: COLOR.to_owned(),
        content: Output::Texture(TextureDesc {
            format: Format::Input(COLOR.to_owned()),
            size: Size::Input {
                input: COLOR.to_owned(),
                scale: 1.0,
            },
            write: TextureWrite::Attachment,
        }),
    }
}

/// The texture linked to an input.
///
/// # Arguments
///
/// * `context` - What the pass knows of this frame.
/// * `name` - Name of the input.
///
/// # Panics
///
/// Panics if no texture is linked to it.
pub fn input_view<'a>(context: &PassContext<'a>, name: &str) -> &'a TextureView {
    match context.input(name) {
        Some(PortResource::Texture { view, .. }) => view,
        _ => panic!("nothing is linked to `{name}`"),
    }
}

/// A texture that the shader of the fragments reads.
///
/// # Arguments
///
/// * `binding` - Number of the binding in the shader.
/// * `sample_type` - What the shader reads in it.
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

/// What a shader reads.
pub enum Resource<'a> {
    Buffer(&'a Buffer),
    Texture(&'a TextureView),
}

/// Gives resources to a shader.
///
/// # Arguments
///
/// * `device` - The device.
/// * `label` - Name for the tools that inspect the card.
/// * `layout` - What the shader expects.
/// * `resources` - The resources, in the order of the bindings.
fn bind(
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

/// A pass that gives every pixel of the image. The image below is at the binding 0.
pub struct ScreenPass {
    layout: BindGroupLayout,
    pipeline: RenderPipeline,
}

impl ScreenPass {
    /// Compiles a pass that covers the image.
    ///
    /// # Arguments
    ///
    /// * `context` - The device and the formats.
    /// * `label` - Name for the tools that inspect the card.
    /// * `shader` - Text of the shader, which comes after `screen.wgsl`.
    /// * `fragment` - The function that gives the colors, in `shader` or in `screen.wgsl`.
    /// * `entries` - What the shader reads, from the binding 1. The image below is at 0.
    ///
    /// # Errors
    ///
    /// Fails if the node has no output named [`COLOR`], or if this output is not a
    /// texture.
    pub fn new(
        context: &PrepareContext,
        label: &str,
        shader: &str,
        fragment: &str,
        entries: &[BindGroupLayoutEntry],
    ) -> Result<Self, RenderError> {
        let format = context.output(COLOR).and_then(|port| port.texture());
        let format = format.ok_or_else(|| RenderError::new("there is no image to draw over"))?;
        let device = context.device;
        let label = Some(label);
        let source = [include_str!("screen.wgsl"), shader].concat();
        let module = device.create_shader_module(ShaderModuleDescriptor {
            label,
            source: ShaderSource::Wgsl(source.into()),
        });
        let below = texture_entry(0, TextureSampleType::Float { filterable: false });
        let entries: Vec<_> = [below].iter().chain(entries).copied().collect();
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label,
            entries: &entries,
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
                entry_point: Some(fragment),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self { layout, pipeline })
    }

    /// A pass that only copies the image below.
    ///
    /// # Arguments
    ///
    /// * `context` - The device and the formats.
    ///
    /// # Errors
    ///
    /// Fails if the node has no output named [`COLOR`], or if this output is not a
    /// texture.
    pub fn copy(context: &PrepareContext) -> Result<Self, RenderError> {
        Self::new(context, "copy", "", "copy", &[])
    }

    /// Draws over the whole image.
    ///
    /// # Arguments
    ///
    /// * `context` - What the pass knows of this frame.
    /// * `label` - Name for the tools that inspect the card.
    /// * `resources` - What the shader reads, from the binding 1.
    ///
    /// # Panics
    ///
    /// Panics if no texture is linked to the input [`COLOR`], or if the node has no
    /// texture output with this name.
    pub fn draw(&self, context: &mut PassContext, label: &str, resources: Vec<Resource>) {
        let mut all = vec![Resource::Texture(input_view(context, COLOR))];
        all.extend(resources);
        let group = bind(context.device, label, &self.layout, &all);
        let color = context.cleared(COLOR, Color::BLACK);
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(color)],
            ..RenderPassDescriptor::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        context.counts.add(1);
    }
}
