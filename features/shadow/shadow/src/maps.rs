use bytemuck::{Zeroable, bytes_of};
use engine_api::ecs::Definition;
use light_render_types::{MAX_SHADOW_MAPS, SHADOWS_RATIO, SceneLights, ShadowMap};
use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindGroupLayout, BindGroupLayoutDescriptor,
    BindGroupLayoutEntry, BindingResource, BindingType, Buffer, BufferBinding, BufferBindingType,
    BufferDescriptor, BufferSize, BufferUsages, DepthBiasState, DepthStencilState, Device, Limits,
    PipelineLayoutDescriptor, RenderPassDescriptor, ShaderModuleDescriptor, ShaderSource,
    ShaderStages, TextureFormat,
};
use render_api::{
    Format, NodeDesc, Output, OutputPort, PassContext, PrepareContext, RenderError, RenderNode,
    Size, TextureDesc, TextureWrite,
};
use scene_render_types::{
    Batch, MESH_SHADER, MeshPass, MeshPipelines, SURFACE_SHADER, SceneMeshes, ViewUniform,
    closest_depth, material_layout,
};
use std::ops::Range;

const DEPTH: TextureFormat = TextureFormat::Depth32Float;

/// Between the uniforms in the buffer. Every card accepts multiples of this.
const STEP: u64 = 256;
/// What is written for each map: the view, then the layers.
const MAP_SIZE: u64 = 2 * STEP;

/// Draws every shadow map in one texture.
pub struct ShadowMaps {
    size: u32,
    gpu: Option<GpuObjects>,
}

struct GpuObjects {
    pipelines: MeshPipelines,
    buffer: Buffer,
    /// Goes to a map with two offsets in the buffer.
    group: BindGroup,
}

impl ShadowMaps {
    /// A node that has not drawn anything yet.
    ///
    /// # Arguments
    ///
    /// * `size` - Height of the texture, in pixels.
    pub fn new(size: u32) -> Self {
        Self { size, gpu: None }
    }
}

impl RenderNode for ShadowMaps {
    fn describe(&self) -> NodeDesc {
        let maps = OutputPort {
            name: "maps".to_owned(),
            content: Output::Texture(TextureDesc {
                format: Format::Exact(DEPTH),
                size: Size::Exact {
                    width: self.size.saturating_mul(SHADOWS_RATIO),
                    height: self.size,
                },
                write: TextureWrite::Attachment,
            }),
        };
        NodeDesc {
            outputs: vec![maps],
            scene: vec![
                Definition::resource::<SceneMeshes>(),
                Definition::resource::<SceneLights>(),
            ],
            limits: Some(Limits {
                max_texture_dimension_2d: self.size.saturating_mul(SHADOWS_RATIO),
                ..Limits::downlevel_webgl2_defaults()
            }),
            ..NodeDesc::default()
        }
    }

    fn prepare(&mut self, context: &PrepareContext) -> Result<(), RenderError> {
        let device = context.device;
        let layout = layout(device);
        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("shadow maps"),
            size: MAP_SIZE * MAX_SHADOW_MAPS as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.gpu = Some(GpuObjects {
            pipelines: pipelines(device, &layout),
            group: group(device, &layout, &buffer),
            buffer,
        });
        Ok(())
    }

    /// The depth is reversed: 0 is far away.
    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let lights = context.scene::<SceneLights>();
        let maps = lights.map_or(&[][..], |lights| &lights.shadows);
        for (offset, map) in offsets().zip(maps) {
            let mut view = ViewUniform::zeroed();
            view.projection = map.projection.to_cols_array_2d();
            let queue = context.queue;
            queue.write_buffer(&gpu.buffer, offset, bytes_of(&view));
            queue.write_buffer(&gpu.buffer, offset + STEP, bytes_of(&map.layers));
        }
        let meshes = context.scene::<SceneMeshes>();
        let depth = context.depth("maps", Some(0.0));
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("shadow maps"),
            depth_stencil_attachment: Some(depth),
            ..RenderPassDescriptor::default()
        });
        let Some(meshes) = meshes else {
            return;
        };
        for (offset, map) in offsets().zip(maps) {
            let [view, layers] = [offset, offset + STEP].map(|offset| offset as u32);
            pass.set_bind_group(0, &gpu.group, &[view, layers]);
            let [width, height] = [self.size * SHADOWS_RATIO, self.size].map(|side| side as f32);
            let area = map.area;
            let [left, top] = [area.x * width, area.y * height];
            pass.set_viewport(left, top, area.z * width, area.w * height, 0.0, 1.0);
            for (batch, instances) in visible(meshes, map) {
                let pipelines = &gpu.pipelines;
                pipelines.draw(&mut pass, meshes, batch, instances, context.counts);
            }
        }
    }
}

/// Of each map in the buffer.
fn offsets() -> impl Iterator<Item = u64> {
    (0..MAX_SHADOW_MAPS as u64).map(|index| index * MAP_SIZE)
}

/// What may have a shadow in this map.
///
/// # Arguments
///
/// * `meshes` - The meshes of the scene.
/// * `map` - The map.
fn visible<'a>(
    meshes: &'a SceneMeshes,
    map: &'a ShadowMap,
) -> impl Iterator<Item = (&'a Batch, Range<u32>)> {
    let batches = meshes.batches.iter();
    batches.flat_map(|batch| {
        let ranges = visible_instances(meshes, batch, map).into_iter();
        ranges.map(move |instances| (batch, instances))
    })
}

/// Instances of a batch that may have a shadow in this map. Neighbors are drawn
/// together.
///
/// # Arguments
///
/// * `meshes` - The meshes of the scene.
/// * `batch` - The batch.
/// * `map` - The map.
fn visible_instances(meshes: &SceneMeshes, batch: &Batch, map: &ShadowMap) -> Vec<Range<u32>> {
    let mut ranges: Vec<Range<u32>> = Vec::new();
    for index in batch.instances.clone() {
        let bounds = meshes.bounds[index as usize];
        if !map.sees(bounds.center, bounds.radius) {
            continue;
        }
        match ranges.last_mut().filter(|range| range.end == index) {
            Some(range) => range.end += 1,
            None => ranges.push(index..index + 1),
        }
    }
    ranges
}

/// What the shader reads for each map: how to look at the scene, and the layers.
///
/// # Arguments
///
/// * `device` - The device.
fn layout(device: &Device) -> BindGroupLayout {
    let entry = |binding| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::VERTEX_FRAGMENT,
        ty: BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: true,
            min_binding_size: None,
        },
        count: None,
    };
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("shadow map"),
        entries: &[entry(0), entry(1)],
    })
}

/// The values of the maps, for the shader. The layers take 16 bytes, because uniforms
/// go by 16 bytes on some cards.
///
/// # Arguments
///
/// * `device` - The device.
/// * `layout` - What the shader expects.
/// * `buffer` - The values of every map.
fn group(device: &Device, layout: &BindGroupLayout, buffer: &Buffer) -> BindGroup {
    let entry = |binding, size| BindGroupEntry {
        binding,
        resource: BindingResource::Buffer(BufferBinding {
            buffer,
            offset: 0,
            size: BufferSize::new(size),
        }),
    };
    device.create_bind_group(&BindGroupDescriptor {
        label: Some("shadow map"),
        layout,
        entries: &[entry(0, size_of::<ViewUniform>() as u64), entry(1, 16)],
    })
}

/// Compiles the shader that draws the meshes in a map.
///
/// # Arguments
///
/// * `device` - The device.
/// * `layout` - What the shader expects for each map.
fn pipelines(device: &Device, layout: &BindGroupLayout) -> MeshPipelines {
    let sources = [MESH_SHADER, SURFACE_SHADER, include_str!("shadow.wgsl")];
    let shader = device.create_shader_module(ShaderModuleDescriptor {
        label: Some("shadow maps"),
        source: ShaderSource::Wgsl(sources.concat().into()),
    });
    let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: Some("shadow maps"),
        bind_group_layouts: &[Some(layout), Some(&material_layout(device))],
        immediate_size: 0,
    });
    let pass = MeshPass {
        label: "shadow maps",
        layout: &layout,
        shader: &shader,
        fragment: "fragment",
        targets: &[],
        depth: Some(depth()),
        is_back_first: false,
    };
    MeshPipelines::new(device, &pass)
}

/// Surfaces are a little further than they are, or they would be in their own shadow.
fn depth() -> DepthStencilState {
    DepthStencilState {
        bias: DepthBiasState {
            constant: 0,
            slope_scale: -2.0,
            clamp: 0.0,
        },
        ..closest_depth(DEPTH)
    }
}
