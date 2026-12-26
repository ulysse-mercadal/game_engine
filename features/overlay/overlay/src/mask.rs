use crate::highlight::Highlighted;
use engine_api::ecs::{Definition, Entity};
use render_api::wgpu::{
    BindGroupLayout, Color, ColorTargetState, ColorWrites, PipelineLayoutDescriptor,
    RenderPassDescriptor, ShaderModuleDescriptor, ShaderSource, TextureFormat,
};
use render_api::{NodeDesc, OutputPort, PassContext, PrepareContext, RenderError, RenderNode};
use scene_render_types::{
    MESH_SHADER, MeshPass, MeshPipelines, SURFACE_SHADER, SceneMeshes, SceneView, material_layout,
};
use std::collections::HashSet;
use std::ops::Range;

pub const MASK: TextureFormat = TextureFormat::Rg8Unorm;

/// The shape of the objects that stand out, even behind others: red where something is
/// selected, green where something is under the mouse.
#[derive(Default)]
pub struct MaskNode {
    gpu: Option<Pipelines>,
}

struct Pipelines {
    layout: BindGroupLayout,
    selected: MeshPipelines,
    hovered: MeshPipelines,
}

impl RenderNode for MaskNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            outputs: vec![OutputPort::attachment("mask", MASK)],
            scene: vec![
                Definition::resource::<SceneView>(),
                Definition::resource::<SceneMeshes>(),
                Definition::resource::<Highlighted>(),
            ],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let device = context.device;
        let label = Some("overlay mask");
        let sources = [MESH_SHADER, SURFACE_SHADER, include_str!("mask.wgsl")];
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
        let writing = |write_mask| {
            let target = ColorTargetState {
                format: MASK,
                blend: None,
                write_mask,
            };
            let pass = MeshPass {
                label: "overlay mask",
                layout: &layout,
                shader: &shader,
                fragment: "fragment",
                targets: &[Some(target)],
                depth: None,
                is_back_first: false,
            };
            MeshPipelines::new(device, &pass)
        };
        self.gpu = Some(Pipelines {
            selected: writing(ColorWrites::RED),
            hovered: writing(ColorWrites::GREEN),
            layout: view_layout,
        });
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let scene = context
            .scene::<SceneView>()
            .zip(context.scene::<SceneMeshes>());
        let highlighted = context.scene::<Highlighted>();
        let mask = context.cleared("mask", Color::TRANSPARENT);
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("overlay mask"),
            color_attachments: &[Some(mask)],
            ..RenderPassDescriptor::default()
        });
        let (Some((view, meshes)), Some(highlighted)) = (scene, highlighted) else {
            return;
        };
        let view = view.group(context.device, &gpu.layout);
        pass.set_bind_group(0, &view, &[]);
        for (pipelines, entities) in [
            (&gpu.selected, &highlighted.selected),
            (&gpu.hovered, &highlighted.hovered),
        ] {
            for batch in &meshes.batches {
                for instances in runs(&meshes.entities, batch.instances.clone(), entities) {
                    pipelines.draw(&mut pass, meshes, batch, instances, context.counts);
                }
            }
        }
    }
}

/// The instances of some entities, as few ranges as possible.
///
/// # Arguments
///
/// * `all` - The entity of each instance.
/// * `range` - The instances to look at.
/// * `wanted` - The entities.
fn runs(all: &[Entity], range: Range<u32>, wanted: &HashSet<Entity>) -> Vec<Range<u32>> {
    let mut runs: Vec<Range<u32>> = Vec::new();
    if wanted.is_empty() {
        return runs;
    }
    for index in range {
        if !wanted.contains(&all[index as usize]) {
            continue;
        }
        match runs.last_mut() {
            Some(last) if last.end == index => last.end += 1,
            _ => runs.push(index..index + 1),
        }
    }
    runs
}
