use crate::cage::{Cage, Elements};
use engine_api::ecs::Definition;
use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, BlendComponent, BlendFactor,
    BlendOperation, BlendState, Buffer, BufferBindingType, Color, ColorTargetState, ColorWrites,
    Device, FragmentState, PipelineLayout, PipelineLayoutDescriptor, RenderPass,
    RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor, ShaderModule,
    ShaderModuleDescriptor, ShaderSource, ShaderStages, TextureFormat, TextureSampleType,
    TextureView, TextureViewDimension, VertexBufferLayout, VertexState, VertexStepMode,
    vertex_attr_array,
};
use render_api::{
    CreateContext, Format, InputKind, InputPort, NodeDesc, NodeKind, Output, OutputPort,
    PassContext, PortResource, PrepareContext, RenderError, RenderNode, Size, TextureDesc,
    TextureKind, TextureWrite,
};
use scene_render_types::{CopyImage, SceneView, VIEW_SHADER};
use serde::Deserialize;

const COLOR: &str = "color";
const DEPTH: &str = "depth";

/// Creates a [`CageNode`].
pub struct CageKind;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoSettings {}

impl NodeKind for CageKind {
    fn id(&self) -> &str {
        "modeling.cage"
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let NoSettings {} = context.settings()?;
        Ok(Box::new(CageNode::default()))
    }
}

/// Draws the mesh that is edited over an image. `depth` is the one of the scene.
#[derive(Default)]
struct CageNode {
    gpu: Option<Pipelines>,
}

struct Pipelines {
    /// Copies the image below.
    copy: CopyImage,
    layout: BindGroupLayout,
    found: RenderPipeline,
    fills: RenderPipeline,
    lines: RenderPipeline,
    points: RenderPipeline,
}

/// A texture that the node reads. A depth is read as a plain number too, since OpenGL
/// cannot load a pixel of a depth.
///
/// # Arguments
///
/// * `name` - The name of the port.
fn input(name: &str) -> InputPort {
    InputPort {
        name: name.to_owned(),
        kind: InputKind::Texture(TextureKind::Float),
        optional: false,
    }
}

impl RenderNode for CageNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            inputs: vec![input(COLOR), input(DEPTH)],
            outputs: vec![OutputPort {
                name: COLOR.to_owned(),
                content: Output::Texture(TextureDesc {
                    format: Format::Input(COLOR.to_owned()),
                    size: Size::Input {
                        input: COLOR.to_owned(),
                        scale: 1.0,
                    },
                    write: TextureWrite::Attachment,
                }),
            }],
            scene: vec![
                Definition::resource::<SceneView>(),
                Definition::resource::<Cage>(),
            ],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let format = context.output(COLOR).and_then(|port| port.texture());
        let format = format.ok_or_else(|| RenderError::new("there is no image to draw over"))?;
        self.gpu = Some(Pipelines::new(context.device, format));
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let [below, depth] = [COLOR, DEPTH].map(|name| texture(context, name));
        let copied = gpu.copy.bind(context.device, below);
        let scene = context.scene::<SceneView>();
        let cage = context.scene::<Cage>().and_then(|cage| cage.0.as_ref());
        let cage = scene.zip(cage).map(|(view, cage)| {
            let resources = [
                Resource::Buffer(&view.buffer),
                Resource::Buffer(&cage.uniform),
                Resource::Texture(depth),
            ];
            (bind(context.device, &gpu.layout, &resources), cage)
        });
        let color = context.cleared(COLOR, Color::BLACK);
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("cage"),
            color_attachments: &[Some(color)],
            ..RenderPassDescriptor::default()
        });
        gpu.copy.draw(&mut pass, &copied);
        context.counts.add(1);
        let Some((group, cage)) = cage else {
            return;
        };
        pass.set_bind_group(0, &group, &[]);
        for (pipeline, elements, vertices) in [
            (&gpu.found, &cage.found.faces, 3),
            (&gpu.fills, &cage.fills, 3),
            (&gpu.lines, &cage.found.edges, 6),
            (&gpu.lines, &cage.lines, 6),
            (&gpu.lines, &cage.normals, 6),
            (&gpu.points, &cage.points, 6),
        ] {
            if let Some(elements) = elements {
                draw(&mut pass, pipeline, elements, vertices);
                context.counts.add(0);
            }
        }
    }
}

/// Each element is an instance.
///
/// # Arguments
///
/// * `pass` - The pass to draw in.
/// * `pipeline` - How to draw the elements.
/// * `elements` - The elements.
/// * `vertices` - How many vertices the card draws for each element.
fn draw(pass: &mut RenderPass, pipeline: &RenderPipeline, elements: &Elements, vertices: u32) {
    pass.set_pipeline(pipeline);
    pass.set_vertex_buffer(0, elements.buffer.slice(..));
    pass.draw(0..vertices, 0..elements.count);
}

/// The texture that is linked to a port.
///
/// # Arguments
///
/// * `context` - What the node can use.
/// * `name` - The name of the port.
///
/// # Panics
///
/// Panics if nothing is linked to it.
fn texture<'a>(context: &PassContext<'a>, name: &str) -> &'a TextureView {
    match context.input(name) {
        Some(PortResource::Texture { view, .. }) => view,
        _ => panic!("nothing is linked to `{name}`"),
    }
}

enum Resource<'a> {
    Buffer(&'a Buffer),
    Texture(&'a TextureView),
}

/// The resources are in the order of the bindings.
///
/// # Arguments
///
/// * `device` - The card.
/// * `layout` - The layout of the bindings.
/// * `resources` - What to bind.
fn bind(device: &Device, layout: &BindGroupLayout, resources: &[Resource]) -> BindGroup {
    let entries = (0..).zip(resources);
    let entries = entries.map(|(binding, resource)| BindGroupEntry {
        binding,
        resource: match resource {
            Resource::Buffer(buffer) => buffer.as_entire_binding(),
            Resource::Texture(view) => BindingResource::TextureView(view),
        },
    });
    device.create_bind_group(&BindGroupDescriptor {
        label: Some("cage"),
        layout,
        entries: &entries.collect::<Vec<_>>(),
    })
}

/// The place of a texture in a layout.
///
/// # Arguments
///
/// * `binding` - The number of its binding.
fn texture_entry(binding: u32) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::VERTEX_FRAGMENT,
        ty: BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable: false },
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

impl Pipelines {
    /// Creates what draws each kind of element.
    ///
    /// # Arguments
    ///
    /// * `device` - The card.
    /// * `format` - The format of the texture to draw in.
    fn new(device: &Device, format: TextureFormat) -> Self {
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("cage"),
            source: ShaderSource::Wgsl([VIEW_SHADER, include_str!("cage.wgsl")].concat().into()),
        });
        let (layout, layout_of_cage) = layouts(device);
        let over = |vertex, fragment, buffer: VertexBufferLayout| {
            let drawing = Drawing {
                shader: &shader,
                layout: &layout_of_cage,
                vertex,
                fragment,
                buffers: &[Some(buffer)],
                target: ColorTargetState {
                    format,
                    blend: Some(KEEP_OPACITY),
                    write_mask: ColorWrites::ALL,
                },
            };
            drawing.pipeline(device)
        };
        let instances = |array_stride, attributes| VertexBufferLayout {
            array_stride,
            step_mode: VertexStepMode::Instance,
            attributes,
        };
        let corners = vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3];
        let ends = vertex_attr_array![0 => Float32x3, 1 => Uint32, 2 => Float32x3, 3 => Uint32];
        let found = vertex_attr_array![
            0 => Float32x3, 1 => Uint32, 2 => Float32x3, 3 => Uint32, 4 => Float32x3, 5 => Uint32,
        ];
        let point = vertex_attr_array![0 => Float32x3, 1 => Uint32];
        Self {
            copy: CopyImage::new(device, format),
            found: over("found_vertex", "found", instances(48, &found)),
            fills: over("fill_vertex", "fill", instances(36, &corners)),
            lines: over("line_vertex", "line", instances(32, &ends)),
            points: over("point_vertex", "point", instances(16, &point)),
            layout,
        }
    }
}

/// Mixes the colors, and leaves the opacity of the image as it is.
const KEEP_OPACITY: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::SrcAlpha,
        dst_factor: BlendFactor::OneMinusSrcAlpha,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

struct Drawing<'a> {
    shader: &'a ShaderModule,
    layout: &'a PipelineLayout,
    vertex: &'a str,
    fragment: &'a str,
    buffers: &'a [Option<VertexBufferLayout<'a>>],
    target: ColorTargetState,
}

impl Drawing<'_> {
    /// Creates the pipeline.
    ///
    /// # Arguments
    ///
    /// * `device` - The card.
    fn pipeline(self, device: &Device) -> RenderPipeline {
        device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("cage"),
            layout: Some(self.layout),
            vertex: VertexState {
                module: self.shader,
                entry_point: Some(self.vertex),
                compilation_options: Default::default(),
                buffers: self.buffers,
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: self.shader,
                entry_point: Some(self.fragment),
                compilation_options: Default::default(),
                targets: &[Some(self.target)],
            }),
            multiview_mask: None,
            cache: None,
        })
    }
}

/// What the shader of the cage reads, then the layout of its pipelines.
///
/// # Arguments
///
/// * `device` - The card.
fn layouts(device: &Device) -> (BindGroupLayout, PipelineLayout) {
    let cage = BindGroupLayoutEntry {
        binding: 1,
        visibility: ShaderStages::VERTEX_FRAGMENT,
        ty: BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("cage"),
        entries: &[SceneView::entry(0), cage, texture_entry(2)],
    });
    let pipeline = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("cage"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    (layout, pipeline)
}
