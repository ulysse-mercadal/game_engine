use crate::{Batch, InstanceData};
use render_api::wgpu::{
    self, ColorTargetState, DepthStencilState, Device, Face, FragmentState, FrontFace, IndexFormat,
    PipelineLayout, PrimitiveState, RenderPass, RenderPipeline, RenderPipelineDescriptor,
    ShaderModule, VertexAttribute, VertexBufferLayout, VertexState, VertexStepMode,
};
use scene_types::Vertex;
use std::ops::Range;

/// WGSL of `vertex()`, which places the vertices of objects, and of the `Fragment` that it
/// gives. It reads the [`ViewUniform`](crate::ViewUniform) in the group 0, binding 0.
pub const MESH_SHADER: &str = include_str!("mesh.wgsl");

const VERTEX_ATTRIBUTES: [VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2];
const INSTANCE_ATTRIBUTES: [VertexAttribute; 3] =
    wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4];

/// Vertex buffers of a pass that draws [`SceneMeshes`]: vertices, then instances.
/// Their attributes are at locations 0 to 5.
pub const VERTEX_BUFFERS: [VertexBufferLayout<'static>; 2] = [
    VertexBufferLayout {
        array_stride: size_of::<Vertex>() as u64,
        step_mode: VertexStepMode::Vertex,
        attributes: &VERTEX_ATTRIBUTES,
    },
    VertexBufferLayout {
        array_stride: size_of::<InstanceData>() as u64,
        step_mode: VertexStepMode::Instance,
        attributes: &INSTANCE_ATTRIBUTES,
    },
];

/// How a pass draws meshes, apart from what the meshes decide.
pub struct MeshPass<'a> {
    pub label: &'a str,
    pub layout: &'a PipelineLayout,
    /// Contains [`MESH_SHADER`].
    pub shader: &'a ShaderModule,
    /// The function that gives the colors.
    pub fragment: &'a str,
    pub targets: &'a [Option<ColorTargetState>],
    pub depth: Option<DepthStencilState>,
}

/// The GPU pipelines of a pass that draws meshes, one for each way of drawing triangles.
pub struct MeshPipelines {
    normal: BySide,
    mirrored: BySide,
}

struct BySide {
    single: RenderPipeline,
    double: RenderPipeline,
}

impl MeshPipelines {
    pub fn new(device: &Device, pass: &MeshPass) -> Self {
        let by_side = |front| BySide {
            single: create(device, pass, front, Some(Face::Back)),
            double: create(device, pass, front, None),
        };
        Self {
            normal: by_side(FrontFace::Ccw),
            mirrored: by_side(FrontFace::Cw),
        }
    }

    /// Draws some instances of a batch. The instances of the scene must be in the second
    /// vertex buffer. `uses_material` is for passes that have its layout at the group 1.
    pub fn draw(
        &self,
        pass: &mut RenderPass,
        batch: &Batch,
        instances: Range<u32>,
        uses_material: bool,
    ) {
        // An empty buffer cannot be bound.
        if batch.mesh.index_count == 0 {
            return;
        }
        pass.set_pipeline(self.get(batch));
        if uses_material {
            pass.set_bind_group(1, &batch.material.group, &[]);
        }
        pass.set_vertex_buffer(0, batch.mesh.vertices.slice(..));
        pass.set_index_buffer(batch.mesh.indices.slice(..), IndexFormat::Uint32);
        pass.draw_indexed(0..batch.mesh.index_count, 0, instances);
    }

    fn get(&self, batch: &Batch) -> &RenderPipeline {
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

fn create(
    device: &Device,
    pass: &MeshPass,
    front_face: FrontFace,
    cull_mode: Option<Face>,
) -> RenderPipeline {
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(pass.label),
        layout: Some(pass.layout),
        vertex: VertexState {
            module: pass.shader,
            entry_point: Some("vertex"),
            compilation_options: Default::default(),
            buffers: &VERTEX_BUFFERS.map(Some),
        },
        primitive: PrimitiveState {
            front_face,
            cull_mode,
            ..PrimitiveState::default()
        },
        depth_stencil: pass.depth.clone(),
        multisample: Default::default(),
        fragment: Some(FragmentState {
            module: pass.shader,
            entry_point: Some(pass.fragment),
            compilation_options: Default::default(),
            targets: pass.targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}
