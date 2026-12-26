use crate::pipelines::Pipelines;
use bytemuck::{Pod, Zeroable, bytes_of};
use engine_api::ecs::Definition;
use light_render_types::SceneLights;
use render_api::wgpu::{
    BindGroup, BindGroupDescriptor, BindGroupEntry, BindingResource, Buffer, BufferDescriptor,
    BufferUsages, Color, CompareFunction, Device, Extent3d, FilterMode, RenderPassDescriptor,
    Sampler, SamplerDescriptor, TextureDescriptor, TextureDimension, TextureFormat, TextureUsages,
    TextureView,
};
use render_api::{
    InputKind, InputPort, NodeDesc, OutputPort, PassContext, PortResource, PrepareContext,
    RenderError, RenderNode, TextureKind, Value, ValuePort, ValueType,
};
use scene_render_types::{SceneMeshes, SceneView};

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
    shadow_sampler: Sampler,
    /// For a pipeline without shadows.
    no_shadows: TextureView,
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
            inputs: vec![InputPort {
                name: "shadows".to_owned(),
                kind: InputKind::Texture(TextureKind::Depth),
                optional: true,
            }],
            outputs: vec![
                OutputPort::attachment("color", COLOR),
                OutputPort::attachment("depth", DEPTH),
            ],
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
            shadow_sampler: shadow_sampler(context.device),
            no_shadows: no_shadows(context.device),
        });
        Ok(())
    }

    /// Without a camera, only the background is visible. A scene without lights is
    /// still drawn, with the ambient light and what objects emit. The depth is
    /// reversed: 0 is far away.
    fn record(&self, context: &mut PassContext) {
        let gpu = self.gpu.as_ref().expect("the node was prepared");
        let settings = Settings {
            ambient: read_color(context, "ambient"),
            padding: 0.0,
        };
        let queue = context.queue;
        queue.write_buffer(&gpu.settings, 0, bytes_of(&settings));

        let meshes = context.scene::<SceneMeshes>();
        let scene = meshes.zip(frame_group(gpu, context));

        let [r, g, b] = read_color(context, "background").map(f64::from);
        let background = context.cleared("color", Color { r, g, b, a: 1.0 });
        let depth = context.depth("depth", Some(0.0));
        let mut pass = context.encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("forward"),
            color_attachments: &[Some(background)],
            depth_stencil_attachment: Some(depth),
            ..RenderPassDescriptor::default()
        });
        if let Some((meshes, frame)) = scene {
            pass.set_bind_group(0, &frame, &[]);
            let Pipelines { solid, blended, .. } = &gpu.pipelines;
            solid.draw_solid(&mut pass, meshes, context.counts);
            blended.draw_blended(&mut pass, meshes, context.counts);
        }
    }
}

/// What is the same for the whole pass. `None` without a camera, or if the lights were
/// not extracted. A scene without lights has an empty list of them, not `None`.
///
/// # Arguments
///
/// * `gpu` - What the node keeps on the card.
/// * `context` - What the pass knows of this frame.
fn frame_group(gpu: &GpuObjects, context: &PassContext) -> Option<BindGroup> {
    let view = context.scene::<SceneView>()?;
    let lights = context.scene::<SceneLights>()?;
    let shadows = match context.input("shadows") {
        Some(PortResource::Texture { view, .. }) => view,
        _ => &gpu.no_shadows,
    };
    let descriptor = BindGroupDescriptor {
        label: Some("forward frame"),
        layout: &gpu.pipelines.frame_layout,
        entries: &[
            entry(0, &view.buffer),
            entry(1, &lights.buffer),
            entry(2, &gpu.settings),
            texture_entry(3, shadows),
            sampler_entry(4, &gpu.shadow_sampler),
            texture_entry(5, &lights.masks.view),
            sampler_entry(6, &lights.masks.sampler),
            texture_entry(7, &lights.lights),
            texture_entry(8, &lights.cells),
        ],
    };
    Some(context.device.create_bind_group(&descriptor))
}

/// A buffer for the shader.
///
/// # Arguments
///
/// * `binding` - Number of the binding in the shader.
/// * `buffer` - The buffer.
fn entry(binding: u32, buffer: &Buffer) -> BindGroupEntry<'_> {
    BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

/// A texture for the shader.
///
/// # Arguments
///
/// * `binding` - Number of the binding in the shader.
/// * `view` - The texture.
fn texture_entry(binding: u32, view: &TextureView) -> BindGroupEntry<'_> {
    BindGroupEntry {
        binding,
        resource: BindingResource::TextureView(view),
    }
}

/// A sampler for the shader.
///
/// # Arguments
///
/// * `binding` - Number of the binding in the shader.
/// * `sampler` - The sampler.
fn sampler_entry(binding: u32, sampler: &Sampler) -> BindGroupEntry<'_> {
    BindGroupEntry {
        binding,
        resource: BindingResource::Sampler(sampler),
    }
}

/// Tells whether a point is as close to the light as what the map has. The depth is
/// reversed: closer is greater.
///
/// # Arguments
///
/// * `device` - The device.
fn shadow_sampler(device: &Device) -> Sampler {
    device.create_sampler(&SamplerDescriptor {
        label: Some("shadows"),
        mag_filter: FilterMode::Linear,
        min_filter: FilterMode::Linear,
        compare: Some(CompareFunction::GreaterEqual),
        ..SamplerDescriptor::default()
    })
}

/// A new texture is full of zeros: everything in it is far away.
///
/// # Arguments
///
/// * `device` - The device.
fn no_shadows(device: &Device) -> TextureView {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some("no shadows"),
        size: Extent3d::default(),
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format: DEPTH,
        usage: TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&Default::default())
}

/// A linear color, black unless the pipeline says otherwise.
///
/// # Arguments
///
/// * `name` - Name of the value.
fn color(name: &str) -> ValuePort {
    ValuePort {
        name: name.to_owned(),
        kind: ValueType::Vec3,
        default: Value::Vector(vec![0.0; 3]),
    }
}

/// A color of the node, black if it has none.
///
/// # Arguments
///
/// * `context` - What the pass knows of this frame.
/// * `name` - Name of the value.
fn read_color(context: &PassContext, name: &str) -> [f32; 3] {
    match context.value(name) {
        Some(Value::Vector(vector)) => std::array::from_fn(|i| vector[i] as f32),
        _ => [0.0; 3],
    }
}
