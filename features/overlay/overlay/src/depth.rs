use engine_api::ecs::Definition;
use render_api::wgpu::{
    BindGroupLayout, PipelineLayoutDescriptor, RenderPassDescriptor, ShaderModuleDescriptor,
    ShaderSource, TextureFormat,
};
use render_api::{
    CreateContext, ExtractContext, Extractor, NodeDesc, NodeKind, OutputPort, PassContext,
    PrepareContext, RenderError, RenderNode,
};
use scene_render_types::{
    MESH_SHADER, MeshPass, MeshPipelines, OpaqueView, SURFACE_SHADER, SceneMeshes, SceneView,
    closest_depth, material_layout,
};
use serde::Deserialize;

const DEPTH: TextureFormat = TextureFormat::Depth32Float;

/// Tells the passes whether the view draws transparent objects opaque.
pub struct ExtractOpaque;

impl Extractor for ExtractOpaque {
    fn provides(&self) -> Definition {
        Definition::resource::<OpaqueView>()
    }

    fn extract(&self, ctx: &mut ExtractContext) -> Result<(), RenderError> {
        let opaque = ctx.settings.get::<OpaqueView>().copied();
        ctx.inputs.insert(opaque.unwrap_or_default());
        Ok(())
    }
}

/// Creates a [`DepthNode`].
pub struct DepthKind;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    /// Whether what is behind transparent objects counts instead of them, unless the view draws them
    /// [opaque](OpaqueView).
    #[serde(default)]
    sees_through: bool,
}

impl NodeKind for DepthKind {
    fn id(&self) -> &str {
        "overlay.depth"
    }

    fn create(&self, context: &CreateContext) -> Result<Box<dyn RenderNode>, RenderError> {
        let Settings { sees_through } = context.settings()?;
        Ok(Box::new(DepthNode {
            sees_through,
            gpu: None,
        }))
    }
}

/// How far the scene is. The other passes cannot count on the pipeline below to tell.
struct DepthNode {
    sees_through: bool,
    gpu: Option<(BindGroupLayout, MeshPipelines)>,
}

impl RenderNode for DepthNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            outputs: vec![OutputPort::attachment("depth", DEPTH)],
            scene: vec![
                Definition::resource::<SceneView>(),
                Definition::resource::<SceneMeshes>(),
                Definition::resource::<OpaqueView>(),
            ],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let device = context.device;
        let label = Some("overlay depth");
        let sources = [MESH_SHADER, SURFACE_SHADER, include_str!("depth.wgsl")];
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label,
            source: ShaderSource::Wgsl(sources.concat().into()),
        });
        let view_layout = SceneView::layout(device);
        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label,
            bind_group_layouts: &[Some(&view_layout), Some(&material_layout(device))],
            immediate_size: 0,
        });
        let pass = MeshPass {
            label: "overlay depth",
            layout: &layout,
            shader: &shader,
            fragment: "fragment",
            targets: &[],
            depth: Some(closest_depth(DEPTH)),
            is_back_first: false,
        };
        self.gpu = Some((view_layout, MeshPipelines::new(device, &pass)));
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let (layout, pipelines) = self.gpu.as_ref().expect("the node was prepared");
        let scene = context
            .scene::<SceneView>()
            .zip(context.scene::<SceneMeshes>());
        let is_opaque = context.scene::<OpaqueView>().is_some_and(|it| it.0);
        let depth = context.depth("depth", Some(0.0));
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("overlay depth"),
            depth_stencil_attachment: Some(depth),
            ..RenderPassDescriptor::default()
        });
        let Some((view, meshes)) = scene else {
            return;
        };
        let view = view.group(context.device, layout);
        pass.set_bind_group(0, &view, &[]);
        match self.sees_through && !is_opaque {
            true => pipelines.draw_solid(&mut pass, meshes, context.counts),
            false => pipelines.draw_all(&mut pass, meshes, context.counts),
        }
    }
}
