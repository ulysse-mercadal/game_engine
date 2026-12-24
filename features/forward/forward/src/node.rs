use crate::pipelines::Pipelines;
use bytemuck::{Pod, Zeroable, bytes_of};
use engine_api::ecs::Definition;
use light_types::SceneLights;
use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, Buffer, BufferDescriptor, BufferUsages, Color,
    IndexFormat, RenderPass, RenderPassDescriptor, TextureFormat,
};
use render_api::{
    Format, NodeDesc, Output, OutputPort, PassContext, PrepareContext, RenderError, RenderNode,
    Size, TextureDesc, TextureWrite, Value, ValuePort, ValueType,
};
use scene_types::render::{Batch, SceneMeshes, SceneView};
use std::iter::zip;

pub const COLOR: TextureFormat = TextureFormat::Rgba16Float;
pub const DEPTH: TextureFormat = TextureFormat::Depth32Float;

/// Draws every mesh of the scene, lit by every light.
#[derive(Default)]
pub struct ForwardNode {
    gpu: Option<GpuObjects>,
}

struct GpuObjects {
    pipelines: Pipelines,
    settings: Buffer,
}

/// Same layout as in WGSL.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Settings {
    ambient: [f32; 3],
    padding: f32,
}

impl RenderNode for ForwardNode {
    fn describe(&self) -> NodeDesc {
        NodeDesc {
            outputs: vec![output("color", COLOR), output("depth", DEPTH)],
            values: vec![color("background"), color("ambient")],
            scene: vec![
                Definition::resource::<SceneView>(),
                Definition::resource::<SceneMeshes>(),
                Definition::resource::<SceneLights>(),
            ],
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        self.gpu = Some(GpuObjects {
            pipelines: Pipelines::new(context.device),
            settings: context.device.create_buffer(&BufferDescriptor {
                label: Some("forward settings"),
                size: size_of::<Settings>() as u64,
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        });
        Ok(())
    }

    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let settings = Settings {
            ambient: read_color(context, "ambient"),
            padding: 0.0,
        };
        let queue = context.queue;
        queue.write_buffer(&gpu.settings, 0, bytes_of(&settings));

        // Without a camera or lights, only the background is visible.
        let meshes = context.scene::<SceneMeshes>();
        let scene = meshes.zip(frame_group(gpu, context));
        let materials = meshes.map_or(Vec::new(), |meshes| material_groups(gpu, context, meshes));

        let [r, g, b] = read_color(context, "background").map(f64::from);
        let background = context.cleared("color", Color { r, g, b, a: 1.0 });
        // The depth is reversed: 0 is far away.
        let depth = context.depth("depth", Some(0.0));
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("forward"),
            color_attachments: &[Some(background)],
            depth_stencil_attachment: Some(depth),
            ..RenderPassDescriptor::default()
        });
        if let Some((meshes, frame)) = scene {
            pass.set_bind_group(0, &frame, &[]);
            pass.set_vertex_buffer(1, meshes.instances.slice(..));
            for (batch, material) in zip(&meshes.batches, &materials) {
                draw(&mut pass, &gpu.pipelines, batch, material);
            }
        }
    }
}

fn draw(pass: &mut RenderPass, pipelines: &Pipelines, batch: &Batch, material: &BindGroup) {
    // An empty buffer cannot be bound.
    if batch.mesh.index_count == 0 {
        return;
    }
    pass.set_pipeline(pipelines.get(batch));
    pass.set_bind_group(1, material, &[]);
    pass.set_vertex_buffer(0, batch.mesh.vertices.slice(..));
    pass.set_index_buffer(batch.mesh.indices.slice(..), IndexFormat::Uint32);
    pass.draw_indexed(0..batch.mesh.index_count, 0, batch.instances.clone());
}

/// What is the same for the whole pass.
fn frame_group(gpu: &GpuObjects, context: &PassContext) -> Option<BindGroup> {
    let view = context.scene::<SceneView>()?;
    let lights = context.scene::<SceneLights>()?;
    let descriptor = BindGroupDescriptor {
        label: Some("forward frame"),
        layout: &gpu.pipelines.frame_layout,
        entries: &[
            entry(0, &view.buffer),
            entry(1, &lights.buffer),
            entry(2, &gpu.settings),
        ],
    };
    Some(context.device.create_bind_group(&descriptor))
}

/// One for each batch.
fn material_groups(
    gpu: &GpuObjects,
    context: &PassContext,
    meshes: &SceneMeshes,
) -> Vec<BindGroup> {
    let batches = meshes.batches.iter();
    let groups = batches.map(|batch| {
        context.device.create_bind_group(&BindGroupDescriptor {
            label: Some("forward material"),
            layout: &gpu.pipelines.material_layout,
            entries: &[entry(0, &batch.material.buffer)],
        })
    });
    groups.collect()
}

fn entry(binding: u32, buffer: &Buffer) -> BindGroupEntry<'_> {
    BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

fn output(name: &str, format: TextureFormat) -> OutputPort {
    OutputPort {
        name: name.to_owned(),
        content: Output::Texture(TextureDesc {
            format: Format::Exact(format),
            size: Size::Viewport { scale: 1.0 },
            write: TextureWrite::Attachment,
        }),
    }
}

/// A linear color, black unless the pipeline says otherwise.
fn color(name: &str) -> ValuePort {
    ValuePort {
        name: name.to_owned(),
        kind: ValueType::Vec3,
        default: Value::Vector(vec![0.0; 3]),
    }
}

fn read_color(context: &PassContext, name: &str) -> [f32; 3] {
    match context.value(name) {
        Some(Value::Vector(vector)) => std::array::from_fn(|i| vector[i] as f32),
        _ => [0.0; 3],
    }
}
