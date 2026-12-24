use crate::node::{COLOR, DEPTH};
use light_render_types::LIGHTS_SHADER;
use render_api::wgpu::{
    BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType,
    BufferBindingType, ColorTargetState, CompareFunction, DepthStencilState, Device,
    PipelineLayoutDescriptor, ShaderModuleDescriptor, ShaderSource, ShaderStages,
};
use scene_render_types::{MESH_SHADER, MeshPass, MeshPipelines, SURFACE_SHADER, material_layout};

const PASS_SHADER: &str = concat!(
    include_str!("reflection.wgsl"),
    include_str!("forward.wgsl")
);

/// What the pass needs to draw meshes.
pub struct Pipelines {
    pub frame_layout: BindGroupLayout,
    pub meshes: MeshPipelines,
}

impl Pipelines {
    pub fn new(device: &Device) -> Self {
        let sources = [MESH_SHADER, SURFACE_SHADER, LIGHTS_SHADER, PASS_SHADER];
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("forward"),
            source: ShaderSource::Wgsl(sources.concat().into()),
        });
        let frame_layout = uniforms(device, "forward frame", 3);
        let material_layout = material_layout(device);
        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("forward"),
            bind_group_layouts: &[Some(&frame_layout), Some(&material_layout)],
            immediate_size: 0,
        });
        let pass = MeshPass {
            label: "forward",
            layout: &layout,
            shader: &shader,
            fragment: "fragment",
            targets: &[Some(ColorTargetState::from(COLOR))],
            depth: Some(DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                // Closer things have a greater depth.
                depth_compare: Some(CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
        };
        Self {
            meshes: MeshPipelines::new(device, &pass),
            frame_layout,
        }
    }
}

/// Layout of a group with only uniforms.
fn uniforms(device: &Device, label: &str, count: u32) -> BindGroupLayout {
    let entries = (0..count).map(|binding| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::VERTEX_FRAGMENT,
        ty: BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    });
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some(label),
        entries: &entries.collect::<Vec<_>>(),
    })
}
