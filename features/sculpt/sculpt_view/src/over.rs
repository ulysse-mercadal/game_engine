use crate::values::{OnCard, Values};
use engine_api::ecs::{Definition, Entity, Resource};
use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, BlendComponent, BlendFactor,
    BlendOperation, BlendState, Color, ColorTargetState, ColorWrites, Device, Face, FragmentState,
    FrontFace, IndexFormat, PipelineLayoutDescriptor, PrimitiveState, RenderPass,
    RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor, ShaderModuleDescriptor,
    ShaderSource, ShaderStages, TextureFormat, TextureSampleType, TextureView,
    TextureViewDimension, VertexBufferLayout, VertexState,
};
use render_api::{
    CreateContext, Format, InputKind, InputPort, NodeDesc, NodeKind, Output, OutputPort,
    PassContext, PortResource, PrepareContext, RenderError, RenderNode, Size, TextureDesc,
    TextureKind, TextureWrite,
};
use scene_render_types::{Batch, CopyImage, SceneMeshes, SceneView, VERTEX_BUFFERS, VIEW_SHADER};
use serde::Deserialize;
use std::iter;
use std::marker::PhantomData;

const COLOR: &str = "color";
const DEPTH: &str = "depth";
pub const LABEL: Option<&str> = Some("sculpture");

/// What multiplies the image of the scene over a sculpture.
pub trait Layer: Send + Sync + 'static {
    /// Id of the kind of node.
    const ID: &str;
    /// What an extractor sends for each mesh.
    type Place: OnCard;
    /// Where the extractor puts it.
    type Values: Resource + AsRef<Option<Values<Self::Place>>>;

    /// What draws it. `None` if the graphics card cannot.
    ///
    /// # Arguments
    ///
    /// * `device` - The graphics card.
    fn shader(device: &Device) -> Option<Shader>;

    /// Makes the values of a mesh ready for the shader. Returns whether they are those of this mesh, and not of another
    /// version of it.
    ///
    /// # Arguments
    ///
    /// * `pass` - Where the mesh is about to be drawn.
    /// * `place` - The values.
    /// * `batch` - Has the mesh.
    fn set(pass: &mut RenderPass, place: &Self::Place, batch: &Batch) -> bool;
}

/// How to draw a layer.
pub struct Shader {
    /// What has to come first in the shader.
    pub start: &'static str,
    /// Has a function `vertex`, and a function `fragment` that gives what multiplies the image.
    pub code: &'static str,
    /// What each vertex has besides those of the scene.
    pub values: Option<VertexBufferLayout<'static>>,
    /// What the shader reads in the group 1.
    pub layout: Option<BindGroupLayout>,
}

/// Multiplies the image by what the shader gives.
const DARKER: BlendState = BlendState {
    color: BlendComponent {
        src_factor: BlendFactor::Dst,
        dst_factor: BlendFactor::Zero,
        operation: BlendOperation::Add,
    },
    alpha: BlendComponent {
        src_factor: BlendFactor::Zero,
        dst_factor: BlendFactor::One,
        operation: BlendOperation::Add,
    },
};

/// Creates an [`OverNode`].
pub struct OverKind<L>(pub PhantomData<L>);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoSettings {}

impl<L: Layer> NodeKind for OverKind<L> {
    fn id(&self) -> &str {
        L::ID
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let NoSettings {} = context.settings()?;
        Ok(Box::new(OverNode::<L> {
            gpu: None,
            layer: PhantomData,
        }))
    }
}

/// Multiplies an image by a layer, where the sculpture is seen. `depth` is the one of the scene.
struct OverNode<L> {
    gpu: Option<Pipelines>,
    layer: PhantomData<L>,
}

struct Pipelines {
    below: CopyImage,
    layout: BindGroupLayout,
    /// `None` if the graphics card cannot draw the layer.
    layer: Option<Sides>,
}

/// What draws a layer on the sides that the scene shows of each mesh.
struct Sides {
    front: RenderPipeline,
    /// The front of what a negative scale turned inside out.
    mirrored: RenderPipeline,
    both: RenderPipeline,
}

impl Sides {
    /// What draws a batch.
    ///
    /// # Arguments
    ///
    /// * `batch` - The batch.
    fn of(&self, batch: &Batch) -> &RenderPipeline {
        match (batch.material.double_sided, batch.mirrored) {
            (true, _) => &self.both,
            (false, true) => &self.mirrored,
            (false, false) => &self.front,
        }
    }
}

impl<L: Layer> RenderNode for OverNode<L> {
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
                Definition::resource::<SceneMeshes>(),
                Definition::resource::<L::Values>(),
            ],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let format = context.output(COLOR).and_then(|port| port.texture());
        let format = format.ok_or_else(|| RenderError::new("there is no image to draw over"))?;
        let shader = L::shader(context.device);
        self.gpu = Some(Pipelines::new(context.device, format, shader));
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let [below, depth] = [COLOR, DEPTH].map(|name| texture(context, name));
        let below = gpu.below.bind(context.device, below);
        let view = context.scene::<SceneView>();
        let group = view.map(|view| gpu.bind(context.device, view, depth));
        let meshes = context.scene::<SceneMeshes>();
        let values = context.scene::<L::Values>();
        let values = values.and_then(|values| values.as_ref().as_ref());
        let output = context.cleared(COLOR, Color::BLACK);
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: LABEL,
            color_attachments: &[Some(output)],
            ..RenderPassDescriptor::default()
        });
        gpu.below.draw(&mut pass, &below);
        context.counts.add(1);
        let (Some(group), Some(meshes), Some(values)) = (group, meshes, values) else {
            return;
        };
        let Some(layer) = &gpu.layer else {
            return;
        };
        for batch in &meshes.batches {
            let Some(place) = values.of(batch.mesh.revision) else {
                continue;
            };
            pass.set_pipeline(layer.of(batch));
            pass.set_bind_group(0, &group, &[]);
            if L::set(&mut pass, place, batch) {
                let count = draw(&mut pass, meshes, batch, values.object);
                context.counts.add(count);
            }
        }
    }
}

impl Pipelines {
    /// Prepares everything that does not change from one frame to the next.
    ///
    /// # Arguments
    ///
    /// * `device` - The graphics card.
    /// * `format` - The one of the image.
    /// * `shader` - What draws the layer.
    fn new(device: &Device, format: TextureFormat, shader: Option<Shader>) -> Self {
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: LABEL,
            entries: &[SceneView::entry(0), image_entry(1)],
        });
        Self {
            below: CopyImage::new(device, format),
            layer: shader.map(|shader| over_meshes(device, format, &layout, shader)),
            layout,
        }
    }

    /// What the shader always reads.
    ///
    /// # Arguments
    ///
    /// * `device` - The graphics card.
    /// * `view` - Where the scene is seen from.
    /// * `depth` - The one of the scene.
    fn bind(&self, device: &Device, view: &SceneView, depth: &TextureView) -> BindGroup {
        device.create_bind_group(&BindGroupDescriptor {
            label: LABEL,
            layout: &self.layout,
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: view.buffer.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(depth),
                },
            ],
        })
    }
}

/// An image that the node reads. The depth is read as a plain number: OpenGL cannot load a pixel
/// of a depth.
///
/// # Arguments
///
/// * `name` - The one of the port.
fn input(name: &str) -> InputPort {
    InputPort {
        name: name.to_owned(),
        kind: InputKind::Texture(TextureKind::Float),
        optional: false,
    }
}

/// The image of an input.
///
/// # Arguments
///
/// * `context` - What has the inputs.
/// * `name` - The one of the port.
fn texture<'a>(context: &PassContext<'a>, name: &str) -> &'a TextureView {
    match context.input(name) {
        Some(PortResource::Texture { view, .. }) => view,
        _ => panic!("nothing is linked to `{name}`"),
    }
}

/// Draws the meshes again to multiply the image below them, with the same sides as the scene.
///
/// # Arguments
///
/// * `device` - The graphics card.
/// * `format` - The one of the image.
/// * `first` - What the shader always reads.
/// * `shader` - What is multiplied.
fn over_meshes(
    device: &Device,
    format: TextureFormat,
    first: &BindGroupLayout,
    shader: Shader,
) -> Sides {
    let source = [
        shader.start,
        VIEW_SHADER,
        include_str!("over.wgsl"),
        shader.code,
    ]
    .concat();
    let module = device.create_shader_module(ShaderModuleDescriptor {
        label: LABEL,
        source: ShaderSource::Wgsl(source.into()),
    });
    let layouts: Vec<_> = iter::once(first).chain(&shader.layout).map(Some).collect();
    let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: LABEL,
        bind_group_layouts: &layouts,
        immediate_size: 0,
    });
    let [vertices, instances] = VERTEX_BUFFERS;
    let mut buffers = vec![Some(vertices), Some(instances)];
    buffers.extend(shader.values.map(Some));
    let create = |front_face, cull_mode| {
        device.create_render_pipeline(&RenderPipelineDescriptor {
            label: LABEL,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            primitive: PrimitiveState {
                front_face,
                cull_mode,
                ..PrimitiveState::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &module,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(ColorTargetState {
                    format,
                    blend: Some(DARKER),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    Sides {
        front: create(FrontFace::Ccw, Some(Face::Back)),
        mirrored: create(FrontFace::Cw, Some(Face::Back)),
        both: create(FrontFace::Ccw, None),
    }
}

/// Draws the object of a batch, if it is there. Returns how many triangles there are.
///
/// # Arguments
///
/// * `pass` - Where to draw, with all that the pipeline needs besides the meshes.
/// * `meshes` - What has the batch.
/// * `batch` - Objects with the same mesh.
/// * `object` - The object.
fn draw(pass: &mut RenderPass, meshes: &SceneMeshes, batch: &Batch, object: Entity) -> u64 {
    let is_object = |it: &u32| meshes.entities[*it as usize] == object;
    let Some(instance) = batch.instances.clone().find(is_object) else {
        return 0;
    };
    let mesh = &batch.mesh;
    pass.set_vertex_buffer(0, mesh.vertices.slice(..));
    pass.set_vertex_buffer(1, meshes.instances.slice(..));
    pass.set_index_buffer(mesh.indices.slice(..), IndexFormat::Uint32);
    let triangles = mesh.triangles(meshes.level(instance));
    let count = triangles.len() as u64 / 3;
    pass.draw_indexed(triangles, 0, instance..instance + 1);
    count
}

/// An image that the fragments read pixel by pixel, in a layout.
///
/// # Arguments
///
/// * `binding` - Its number in the shader.
pub fn image_entry(binding: u32) -> BindGroupLayoutEntry {
    BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty: BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable: false },
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}
