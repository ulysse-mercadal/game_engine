use crate::common::{Resource, bind, texture_output, view_entry};
use engine_api::ecs::Definition;
use render_api::wgpu::{
    BindGroupLayout, BindGroupLayoutDescriptor, CompareFunction, DepthStencilState,
    PipelineLayoutDescriptor, RenderPassDescriptor, ShaderModuleDescriptor, ShaderSource,
    TextureFormat,
};
use render_api::{NodeDesc, PassContext, PrepareContext, RenderError, RenderNode};
use scene_render_types::{
    MESH_SHADER, MeshPass, MeshPipelines, SURFACE_SHADER, SceneMeshes, SceneView, material_layout,
};

const DEPTH: TextureFormat = TextureFormat::Depth32Float;

/// How far the scene is. The other passes cannot count on the pipeline below to tell.
#[derive(Default)]
pub struct DepthNode {
    gpu: Option<(BindGroupLayout, MeshPipelines)>,
}

impl RenderNode for DepthNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            outputs: vec![texture_output("depth", DEPTH)],
            scene: vec![
                Definition::resource::<SceneView>(),
                Definition::resource::<SceneMeshes>(),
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
        let view_layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label,
            entries: &[view_entry(0)],
        });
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
            depth: Some(DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                // Closer things have a greater depth.
                depth_compare: Some(CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
        };
        self.gpu = Some((view_layout, MeshPipelines::new(device, &pass)));
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let (layout, pipelines) = self.gpu.as_ref().expect("the node was prepared");
        let scene = context
            .scene::<SceneView>()
            .zip(context.scene::<SceneMeshes>());
        let depth = context.depth("depth", Some(0.0));
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("overlay depth"),
            depth_stencil_attachment: Some(depth),
            ..RenderPassDescriptor::default()
        });
        let Some((view, meshes)) = scene else {
            return;
        };
        let view = [Resource::Buffer(&view.buffer)];
        let view = bind(context.device, "overlay view", layout, &view);
        pass.set_bind_group(0, &view, &[]);
        pass.set_vertex_buffer(1, meshes.instances.slice(..));
        for batch in &meshes.batches {
            pipelines.draw(&mut pass, batch, batch.instances.clone(), true);
        }
    }
}
