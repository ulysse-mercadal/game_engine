use crate::COLOR;
use engine_api::ecs::Definition;
use render_api::wgpu::{
    BindGroupLayout, Color, CompareFunction, DepthStencilState, PipelineLayoutDescriptor,
    RenderPassDescriptor, ShaderModuleDescriptor, ShaderSource, TextureFormat,
};
use render_api::{
    CreateContext, NodeDesc, NodeKind, OutputPort, PassContext, PrepareContext, RenderError,
    RenderNode,
};
use scene_render_types::{
    MESH_SHADER, MeshPass, MeshPipelines, SURFACE_SHADER, SceneMeshes, SceneView, material_layout,
};
use serde::Deserialize;

const DEPTH: TextureFormat = TextureFormat::Depth32Float;

/// Creates a [`SurfaceNode`].
pub struct SurfaceKind;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    show: Show,
}

/// What the colors of the image mean.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Show {
    /// The colors of the materials.
    Unlit,
    /// Where surfaces look.
    Normals,
    /// How far they are.
    Depth,
}

impl Show {
    /// Function of the shader.
    fn entry_point(self) -> &'static str {
        match self {
            Self::Unlit => "unlit",
            Self::Normals => "normals",
            Self::Depth => "depth",
        }
    }
}

impl NodeKind for SurfaceKind {
    fn id(&self) -> &str {
        "debug.surface"
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let Settings { show } = context.settings()?;
        Ok(Box::new(SurfaceNode { show, gpu: None }))
    }
}

/// Draws one property of the surface of every object.
struct SurfaceNode {
    show: Show,
    gpu: Option<GpuObjects>,
}

struct GpuObjects {
    view: BindGroupLayout,
    meshes: MeshPipelines,
}

impl RenderNode for SurfaceNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            outputs: vec![
                OutputPort::attachment("color", COLOR),
                OutputPort::attachment("depth", DEPTH),
            ],
            scene: vec![
                Definition::resource::<SceneView>(),
                Definition::resource::<SceneMeshes>(),
            ],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let device = context.device;
        let label = "debug surface";
        let sources = [MESH_SHADER, SURFACE_SHADER, include_str!("surface.wgsl")];
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some(label),
            source: ShaderSource::Wgsl(sources.concat().into()),
        });
        let view = SceneView::layout(device);
        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(&view), Some(&material_layout(device))],
            immediate_size: 0,
        });
        let pass = MeshPass {
            label,
            layout: &layout,
            shader: &shader,
            fragment: self.show.entry_point(),
            targets: &[Some(COLOR.into())],
            depth: Some(DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                // Closer things have a greater depth.
                depth_compare: Some(CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
        };
        let meshes = MeshPipelines::new(device, &pass);
        self.gpu = Some(GpuObjects { view, meshes });
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let view = context.scene::<SceneView>();
        let scene = view.zip(context.scene::<SceneMeshes>());
        let color = context.cleared("color", Color::BLACK);
        let depth = context.depth("depth", Some(0.0));
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("debug surface"),
            color_attachments: &[Some(color)],
            depth_stencil_attachment: Some(depth),
            ..RenderPassDescriptor::default()
        });
        let Some((view, meshes)) = scene else {
            return;
        };
        pass.set_bind_group(0, &view.group(context.device, &gpu.view), &[]);
        pass.set_vertex_buffer(1, meshes.instances.slice(..));
        for batch in &meshes.batches {
            gpu.meshes
                .draw(&mut pass, batch, batch.instances.clone(), true);
        }
    }
}
