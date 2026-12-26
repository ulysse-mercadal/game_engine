use crate::node::{COLOR, DEPTH};
use light_render_types::{LIGHTS_SHADER, SHADOWS_SHADER};
use render_api::wgpu::{
    BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType, BlendState,
    BufferBindingType, ColorTargetState, DepthStencilState, Device, PipelineLayoutDescriptor,
    SamplerBindingType, ShaderModuleDescriptor, ShaderSource, ShaderStages, TextureSampleType,
    TextureViewDimension,
};
use scene_render_types::{
    MESH_SHADER, MeshPass, MeshPipelines, SURFACE_SHADER, closest_depth, material_layout,
};

const PASS_SHADER: &str = concat!(
    include_str!("reflection.wgsl"),
    include_str!("forward.wgsl")
);

/// What the pass needs to draw meshes.
pub struct Pipelines {
    pub frame_layout: BindGroupLayout,
    /// What hides the rest.
    pub solid: MeshPipelines,
    /// What is seen through. It does not hide anything, whatever the order.
    pub blended: MeshPipelines,
}

impl Pipelines {
    /// Compiles the shader of the pass.
    ///
    /// # Arguments
    ///
    /// * `device` - The device.
    pub fn new(device: &Device) -> Self {
        let sources = [
            MESH_SHADER,
            SURFACE_SHADER,
            LIGHTS_SHADER,
            SHADOWS_SHADER,
            PASS_SHADER,
        ];
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("forward"),
            source: ShaderSource::Wgsl(sources.concat().into()),
        });
        let frame_layout = frame_layout(device);
        let material_layout = material_layout(device);
        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("forward"),
            bind_group_layouts: &[Some(&frame_layout), Some(&material_layout)],
            immediate_size: 0,
        });
        let solid = MeshPass {
            label: "forward",
            layout: &layout,
            shader: &shader,
            fragment: "fragment",
            targets: &[Some(ColorTargetState::from(COLOR))],
            depth: Some(closest_depth(DEPTH)),
            is_back_first: false,
        };
        let blended = MeshPass {
            label: "forward blended",
            targets: &[Some(ColorTargetState {
                blend: Some(BlendState::ALPHA_BLENDING),
                ..COLOR.into()
            })],
            depth: Some(DepthStencilState {
                depth_write_enabled: Some(false),
                ..closest_depth(DEPTH)
            }),
            is_back_first: true,
            ..solid
        };
        Self {
            solid: MeshPipelines::new(device, &solid),
            blended: MeshPipelines::new(device, &blended),
            frame_layout,
        }
    }
}

/// The view, the lights and the settings of the pass, then the shadows, the
/// masks, and the tables of the lights.
///
/// # Arguments
///
/// * `device` - The device.
fn frame_layout(device: &Device) -> BindGroupLayout {
    let uniform = BindingType::Buffer {
        ty: BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let shadows = BindingType::Texture {
        sample_type: TextureSampleType::Depth,
        view_dimension: TextureViewDimension::D2,
        multisampled: false,
    };
    let shadow_sampler = BindingType::Sampler(SamplerBindingType::Comparison);
    let masks = BindingType::Texture {
        sample_type: TextureSampleType::Float { filterable: true },
        view_dimension: TextureViewDimension::D2Array,
        multisampled: false,
    };
    let table = BindingType::Texture {
        sample_type: TextureSampleType::Uint,
        view_dimension: TextureViewDimension::D2,
        multisampled: false,
    };
    let kinds = [
        uniform,
        uniform,
        uniform,
        shadows,
        shadow_sampler,
        masks,
        BindingType::Sampler(SamplerBindingType::Filtering),
        table,
        table,
    ];
    let entries = kinds.into_iter().zip(0..);
    let entries = entries.map(|(ty, binding)| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::VERTEX_FRAGMENT,
        ty,
        count: None,
    });
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("forward frame"),
        entries: &entries.collect::<Vec<_>>(),
    })
}
