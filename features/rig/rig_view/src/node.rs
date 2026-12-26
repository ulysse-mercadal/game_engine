use crate::colors::{Colors, WeightColors};
use engine_api::ecs::Definition;
use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, Buffer, Color, Device, FragmentState,
    IndexFormat, PipelineLayoutDescriptor, RenderPass, RenderPassDescriptor, RenderPipeline,
    RenderPipelineDescriptor, ShaderModuleDescriptor, ShaderSource, ShaderStages, TextureFormat,
    TextureSampleType, TextureView, TextureViewDimension, VertexAttribute, VertexBufferLayout,
    VertexState, VertexStepMode, vertex_attr_array,
};
use render_api::{
    CreateContext, Format, InputKind, InputPort, NodeDesc, NodeKind, Output, OutputPort,
    PassContext, PortResource, PrepareContext, RenderError, RenderNode, Size, TextureDesc,
    TextureKind, TextureWrite,
};
use scene_render_types::{Batch, CopyImage, SceneMeshes, SceneView, VERTEX_BUFFERS, VIEW_SHADER};
use serde::Deserialize;

const COLOR: &str = "color";
const DEPTH: &str = "depth";
const LABEL: Option<&str> = Some("weights of a bone");
const WEIGHT: [VertexAttribute; 1] = vertex_attr_array![7 => Float32];

/// Creates a [`WeightsNode`].
pub struct WeightsKind;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoSettings {}

impl NodeKind for WeightsKind {
    fn id(&self) -> &str {
        "rig.weights"
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let NoSettings {} = context.settings()?;
        Ok(Box::new(WeightsNode::default()))
    }
}

/// Draws weights over an image. `depth` is the one of the scene.
#[derive(Default)]
struct WeightsNode {
    gpu: Option<Pipelines>,
}

struct Pipelines {
    below: CopyImage,
    layout: BindGroupLayout,
    weights: RenderPipeline,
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

impl RenderNode for WeightsNode {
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
                Definition::resource::<WeightColors>(),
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
        let below = gpu.below.bind(context.device, below);
        let view = context.scene::<SceneView>();
        let group = view.map(|view| gpu.bind(context.device, view, depth));
        let meshes = context.scene::<SceneMeshes>();
        let colors = context.scene::<WeightColors>();
        let colors = colors.and_then(|colors| colors.0.as_ref());
        let output = context.cleared(COLOR, Color::BLACK);
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: LABEL,
            color_attachments: &[Some(output)],
            ..RenderPassDescriptor::default()
        });
        gpu.below.draw(&mut pass, &below);
        context.counts.add(1);
        let (Some(group), Some(meshes), Some(colors)) = (group, meshes, colors) else {
            return;
        };
        pass.set_pipeline(&gpu.weights);
        pass.set_bind_group(0, &group, &[]);
        for batch in &meshes.batches {
            if let Some(weights) = colors.of(batch.mesh.revision) {
                context
                    .counts
                    .add(draw(&mut pass, meshes, batch, colors, weights));
            }
        }
    }
}

/// Draws the object of a batch that has colors. Returns how many triangles there are.
///
/// # Arguments
///
/// * `pass` - Where to draw, with its pipeline.
/// * `meshes` - What has the batch.
/// * `batch` - Objects with the same mesh.
/// * `colors` - Tells which object it is.
/// * `weights` - One for each vertex of the mesh.
fn draw(
    pass: &mut RenderPass,
    meshes: &SceneMeshes,
    batch: &Batch,
    colors: &Colors,
    weights: &Buffer,
) -> u64 {
    let is_object = |it: &u32| meshes.entities[*it as usize] == colors.object();
    let Some(instance) = batch.instances.clone().find(is_object) else {
        return 0;
    };
    let mesh = &batch.mesh;
    pass.set_vertex_buffer(0, mesh.vertices.slice(..));
    pass.set_vertex_buffer(1, meshes.instances.slice(..));
    pass.set_vertex_buffer(2, weights.slice(..));
    pass.set_index_buffer(mesh.indices.slice(..), IndexFormat::Uint32);
    let triangles = mesh.triangles(meshes.level(instance));
    let count = triangles.len() as u64 / 3;
    pass.draw_indexed(triangles, 0, instance..instance + 1);
    count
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

impl Pipelines {
    /// Prepares everything that does not change from one frame to the next.
    ///
    /// # Arguments
    ///
    /// * `device` - The graphics card.
    /// * `format` - The one of the image.
    fn new(device: &Device, format: TextureFormat) -> Self {
        let source = [VIEW_SHADER, include_str!("weights.wgsl")].concat();
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: LABEL,
            source: ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: LABEL,
            entries: &[SceneView::entry(0), depth_entry(1)],
        });
        let pipeline_layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: LABEL,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let [vertices, instances] = VERTEX_BUFFERS;
        let weights = VertexBufferLayout {
            array_stride: size_of::<f32>() as u64,
            step_mode: VertexStepMode::Vertex,
            attributes: &WEIGHT,
        };
        let weights = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: LABEL,
            layout: Some(&pipeline_layout),
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(vertices), Some(instances), Some(weights)],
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
        Self {
            below: CopyImage::new(device, format),
            layout,
            weights,
        }
    }

    /// What the shader reads.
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

/// The depth of the scene, in a layout.
///
/// # Arguments
///
/// * `binding` - Its number in the shader.
fn depth_entry(binding: u32) -> BindGroupLayoutEntry {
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
