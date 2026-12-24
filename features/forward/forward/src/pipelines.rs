use crate::node::{COLOR, DEPTH};
use light_types::LIGHTS_SHADER;
use render_api::wgpu::{
    BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType,
    BufferBindingType, ColorTargetState, CompareFunction, DepthStencilState, Device, Face,
    FragmentState, FrontFace, PipelineLayout, PipelineLayoutDescriptor, PrimitiveState,
    RenderPipeline, RenderPipelineDescriptor, ShaderModule, ShaderModuleDescriptor, ShaderSource,
    ShaderStages, VertexState,
};
use scene_types::render::{Batch, SURFACE_SHADER, VERTEX_BUFFERS};

const PASS_SHADER: &str = concat!(
    include_str!("reflection.wgsl"),
    include_str!("forward.wgsl")
);

/// The GPU pipelines of the pass, one for each way of drawing triangles.
pub struct Pipelines {
    pub frame_layout: BindGroupLayout,
    pub material_layout: BindGroupLayout,
    normal: BySide,
    mirrored: BySide,
}

struct BySide {
    single: RenderPipeline,
    double: RenderPipeline,
}

impl Pipelines {
    pub fn new(device: &Device) -> Self {
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("forward"),
            source: ShaderSource::Wgsl(
                [SURFACE_SHADER, LIGHTS_SHADER, PASS_SHADER].concat().into(),
            ),
        });
        let frame_layout = uniforms(device, "forward frame", 3);
        let material_layout = uniforms(device, "forward material", 1);
        let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
            label: Some("forward"),
            bind_group_layouts: &[Some(&frame_layout), Some(&material_layout)],
            immediate_size: 0,
        });
        let by_side = |front| BySide {
            single: create(device, &layout, &shader, front, Some(Face::Back)),
            double: create(device, &layout, &shader, front, None),
        };
        Self {
            normal: by_side(FrontFace::Ccw),
            mirrored: by_side(FrontFace::Cw),
            frame_layout,
            material_layout,
        }
    }

    pub fn get(&self, batch: &Batch) -> &RenderPipeline {
        let sides = if batch.mirrored {
            &self.mirrored
        } else {
            &self.normal
        };
        if batch.material.double_sided {
            &sides.double
        } else {
            &sides.single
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

fn create(
    device: &Device,
    layout: &PipelineLayout,
    shader: &ShaderModule,
    front_face: FrontFace,
    cull_mode: Option<Face>,
) -> RenderPipeline {
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("forward"),
        layout: Some(layout),
        vertex: VertexState {
            module: shader,
            entry_point: None,
            compilation_options: Default::default(),
            buffers: &VERTEX_BUFFERS.map(Some),
        },
        primitive: PrimitiveState {
            front_face,
            cull_mode,
            ..PrimitiveState::default()
        },
        depth_stencil: Some(DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            // Closer things have a greater depth.
            depth_compare: Some(CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: Some(FragmentState {
            module: shader,
            entry_point: None,
            compilation_options: Default::default(),
            targets: &[Some(ColorTargetState::from(COLOR))],
        }),
        multiview_mask: None,
        cache: None,
    })
}
