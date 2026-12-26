use crate::COLOR;
use crate::edges::SceneEdges;
use engine_api::ecs::Definition;
use render_api::wgpu::{
    BindGroupLayout, Color, ColorTargetState, Device, FragmentState, IndexFormat,
    PipelineLayoutDescriptor, PrimitiveState, PrimitiveTopology, RenderPass, RenderPassDescriptor,
    RenderPipeline, RenderPipelineDescriptor, ShaderModuleDescriptor, ShaderSource, VertexState,
};
use render_api::{
    CreateContext, DrawCounts, NodeDesc, NodeKind, OutputPort, PassContext, PrepareContext,
    RenderError, RenderNode,
};
use scene_render_types::{MESH_SHADER, SceneMeshes, SceneView, VERTEX_BUFFERS};
use serde::Deserialize;

const BACKGROUND: Color = Color {
    r: 0.012,
    g: 0.014,
    b: 0.018,
    a: 1.0,
};

/// Creates a [`WireframeNode`].
pub struct WireframeKind;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoSettings {}

impl NodeKind for WireframeKind {
    fn id(&self) -> &str {
        "debug.wireframe"
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let NoSettings {} = context.settings()?;
        Ok(Box::new(WireframeNode::default()))
    }
}

/// Draws the sides of every triangle, even behind others.
#[derive(Default)]
struct WireframeNode {
    gpu: Option<(BindGroupLayout, RenderPipeline)>,
}

impl RenderNode for WireframeNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            outputs: vec![OutputPort::attachment("color", COLOR)],
            scene: vec![
                Definition::resource::<SceneView>(),
                Definition::resource::<SceneMeshes>(),
                Definition::resource::<SceneEdges>(),
            ],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let device = context.device;
        let view = SceneView::layout(device);
        let shader = include_str!("wireframe.wgsl");
        let pipeline = lines_pipeline(device, "wireframe", shader, &view, COLOR.into());
        self.gpu = Some((view, pipeline));
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let (layout, pipeline) = self.gpu.as_ref().expect("the node was prepared");
        let scene = context
            .scene::<SceneView>()
            .zip(context.scene::<SceneMeshes>());
        let edges = context.scene::<SceneEdges>();
        let color = context.cleared("color", BACKGROUND);
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("wireframe"),
            color_attachments: &[Some(color)],
            ..RenderPassDescriptor::default()
        });
        let (Some((view, meshes)), Some(edges)) = (scene, edges) else {
            return;
        };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &view.group(context.device, layout), &[]);
        draw_lines(&mut pass, meshes, edges, context.counts);
    }
}

/// What draws the lines of the meshes.
///
/// # Arguments
///
/// * `device` - The card.
/// * `label` - Name for the tools that inspect the card.
/// * `shader` - The function `fragment`, that gives the color of a line.
/// * `group` - What the shader reads.
/// * `target` - The image to draw in.
pub fn lines_pipeline(
    device: &Device,
    label: &str,
    shader: &str,
    group: &BindGroupLayout,
    target: ColorTargetState,
) -> RenderPipeline {
    let label = Some(label);
    let shader = device.create_shader_module(ShaderModuleDescriptor {
        label,
        source: ShaderSource::Wgsl([MESH_SHADER, shader].concat().into()),
    });
    let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label,
        bind_group_layouts: &[Some(group)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label,
        layout: Some(&layout),
        vertex: VertexState {
            module: &shader,
            entry_point: Some("vertex"),
            compilation_options: Default::default(),
            buffers: &VERTEX_BUFFERS.map(Some),
        },
        primitive: PrimitiveState {
            topology: PrimitiveTopology::LineList,
            ..PrimitiveState::default()
        },
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(FragmentState {
            module: &shader,
            entry_point: Some("fragment"),
            compilation_options: Default::default(),
            targets: &[Some(target)],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Draws the sides of the triangles of every object that can be seen, with the pipeline of the pass.
///
/// # Arguments
///
/// * `pass` - Where to draw.
/// * `meshes` - The objects.
/// * `edges` - The sides of the triangles.
/// * `counts` - What was drawn in the frame.
pub fn draw_lines(
    pass: &mut RenderPass,
    meshes: &SceneMeshes,
    edges: &SceneEdges,
    counts: &DrawCounts,
) {
    pass.set_vertex_buffer(1, meshes.instances.slice(..));
    for batch in &meshes.batches {
        let Some(edges) = edges.0.get(&batch.mesh.revision) else {
            continue;
        };
        pass.set_vertex_buffer(0, batch.mesh.vertices.slice(..));
        pass.set_index_buffer(edges.indices.slice(..), IndexFormat::Uint32);
        for instances in &batch.visible {
            counts.add(0);
            pass.draw_indexed(0..edges.index_count, 0, instances.clone());
        }
    }
}
