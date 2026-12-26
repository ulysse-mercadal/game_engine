use crate::{Batch, InstanceData, SceneMeshes};
use render_api::DrawCounts;
use render_api::wgpu::{
    self, ColorTargetState, CompareFunction, DepthStencilState, Device, Face, FragmentState,
    FrontFace, IndexFormat, PipelineLayout, PrimitiveState, RenderPass, RenderPipeline,
    RenderPipelineDescriptor, ShaderModule, TextureFormat, VertexAttribute, VertexBufferLayout,
    VertexState, VertexStepMode,
};
use scene_types::Vertex;
use std::ops::Range;

/// WGSL of `vertex()`, which places the vertices of objects, and of the `Fragment` that it
/// gives. It reads the [`ViewUniform`](crate::ViewUniform) in the group 0, binding 0.
pub const MESH_SHADER: &str = concat!(include_str!("view.wgsl"), include_str!("mesh.wgsl"));

const VERTEX_ATTRIBUTES: [VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 7 => Unorm8x4];
const INSTANCE_ATTRIBUTES: [VertexAttribute; 4] =
    wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Uint32];

/// Vertex buffers of a pass that draws [`SceneMeshes`]: vertices, then instances.
/// Their attributes are at locations 0 to 7.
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

/// Keeps what is closest. Clear the depth with 0, which is far away: closer things have a
/// greater depth.
///
/// # Arguments
///
/// * `format` - Format of the depth.
pub fn closest_depth(format: TextureFormat) -> DepthStencilState {
    DepthStencilState {
        format,
        depth_write_enabled: Some(true),
        depth_compare: Some(CompareFunction::Greater),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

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
    /// Whether the back of a double-sided mesh is drawn before its front, for a pass where one shows through the
    /// other.
    pub is_back_first: bool,
}

/// The GPU pipelines of a pass that draws meshes, one for each way of drawing triangles.
pub struct MeshPipelines {
    normal: BySide,
    mirrored: BySide,
}

struct BySide {
    single: [RenderPipeline; 1],
    /// One after the other.
    double: Vec<RenderPipeline>,
}

impl MeshPipelines {
    /// Compiles the shader, for each side that a mesh can show.
    ///
    /// # Arguments
    ///
    /// * `device` - The device.
    /// * `pass` - The shader, and where it draws.
    pub fn new(device: &Device, pass: &MeshPass) -> Self {
        let by_side = |front| BySide {
            single: [create(device, pass, front, Some(Face::Back))],
            double: match pass.is_back_first {
                true => vec![
                    create(device, pass, front, Some(Face::Front)),
                    create(device, pass, front, Some(Face::Back)),
                ],
                false => vec![create(device, pass, front, None)],
            },
        };
        Self {
            normal: by_side(FrontFace::Ccw),
            mirrored: by_side(FrontFace::Cw),
        }
    }

    /// Draws everything that the eye may see. What is behind other objects is left out, so a pass that sees through
    /// them has to draw [`Batch::visible`] instead. The pass must have the layout of the materials at the
    /// group 1.
    ///
    /// # Arguments
    ///
    /// * `pass` - The pass.
    /// * `meshes` - The meshes of the scene.
    /// * `counts` - Where to count what is drawn.
    pub fn draw_all(&self, pass: &mut RenderPass, meshes: &SceneMeshes, counts: &DrawCounts) {
        for batch in &meshes.batches {
            self.draw_shown(pass, meshes, batch, counts);
        }
    }

    /// The same, without what is seen through.
    ///
    /// # Arguments
    ///
    /// * `pass` - The pass.
    /// * `meshes` - The meshes of the scene.
    /// * `counts` - Where to count what is drawn.
    pub fn draw_solid(&self, pass: &mut RenderPass, meshes: &SceneMeshes, counts: &DrawCounts) {
        for batch in meshes.batches.iter().filter(|it| !it.is_blended()) {
            self.draw_shown(pass, meshes, batch, counts);
        }
    }

    /// Draws what is seen through, from the furthest to the closest.
    ///
    /// # Arguments
    ///
    /// * `pass` - The pass.
    /// * `meshes` - The meshes of the scene.
    /// * `counts` - Where to count what is drawn.
    pub fn draw_blended(&self, pass: &mut RenderPass, meshes: &SceneMeshes, counts: &DrawCounts) {
        let same = meshes.blended.chunk_by(|(a, _), (b, _)| a == b);
        for run in same {
            let batch = &meshes.batches[run[0].0];
            if !bind(pass, meshes, batch) {
                continue;
            }
            for (_, instance) in run {
                self.draw_bound(pass, meshes, batch, *instance..instance + 1, counts);
            }
        }
    }

    /// Draws what the eye may see of a batch.
    ///
    /// # Arguments
    ///
    /// * `pass` - The pass.
    /// * `meshes` - The meshes of the scene.
    /// * `batch` - The batch.
    /// * `counts` - Where to count what is drawn.
    fn draw_shown(
        &self,
        pass: &mut RenderPass,
        meshes: &SceneMeshes,
        batch: &Batch,
        counts: &DrawCounts,
    ) {
        for instances in &batch.shown {
            self.draw(pass, meshes, batch, instances.clone(), counts);
        }
    }

    /// Draws some instances of a batch, like [`draw_all`](Self::draw_all), each one with the
    /// version of the mesh that it shows. An empty mesh is left out, because its buffer cannot be bound.
    ///
    /// # Arguments
    ///
    /// * `pass` - The pass.
    /// * `meshes` - The meshes of the scene.
    /// * `batch` - The batch.
    /// * `instances` - The instances, among those of the batch.
    /// * `counts` - Where to count what is drawn.
    pub fn draw(
        &self,
        pass: &mut RenderPass,
        meshes: &SceneMeshes,
        batch: &Batch,
        instances: Range<u32>,
        counts: &DrawCounts,
    ) {
        if bind(pass, meshes, batch) {
            self.draw_bound(pass, meshes, batch, instances, counts);
        }
    }

    /// The same, once the pass has what the batch is made of.
    ///
    /// # Arguments
    ///
    /// * `pass` - The pass.
    /// * `meshes` - The meshes of the scene.
    /// * `batch` - The batch.
    /// * `instances` - The instances, among those of the batch.
    /// * `counts` - Where to count what is drawn.
    fn draw_bound(
        &self,
        pass: &mut RenderPass,
        meshes: &SceneMeshes,
        batch: &Batch,
        instances: Range<u32>,
        counts: &DrawCounts,
    ) {
        for pipeline in self.get(batch) {
            pass.set_pipeline(pipeline);
            for (instances, level) in meshes.by_level(instances.clone()) {
                let triangles = batch.mesh.triangles(level);
                counts.add((triangles.len() / 3 * instances.len()) as u64);
                pass.draw_indexed(triangles, 0, instances);
            }
        }
    }

    /// The pipelines for a batch, one after the other.
    ///
    /// # Arguments
    ///
    /// * `batch` - The batch.
    fn get(&self, batch: &Batch) -> &[RenderPipeline] {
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

/// Gives to a pass what a batch is made of. Returns whether there is something to draw.
///
/// # Arguments
///
/// * `pass` - The pass.
/// * `meshes` - The meshes of the scene.
/// * `batch` - The batch.
fn bind(pass: &mut RenderPass, meshes: &SceneMeshes, batch: &Batch) -> bool {
    let is_seen = batch.mesh.index_count > 0;
    if is_seen {
        pass.set_bind_group(1, &batch.material.group, &[]);
        pass.set_vertex_buffer(0, batch.mesh.vertices.slice(..));
        pass.set_vertex_buffer(1, meshes.instances.slice(..));
        pass.set_index_buffer(batch.mesh.indices.slice(..), IndexFormat::Uint32);
    }
    is_seen
}

/// Compiles the shader for one side.
///
/// # Arguments
///
/// * `device` - The device.
/// * `pass` - The shader, and where it draws.
/// * `front_face` - Which way the corners of a triangle turn when it is seen from the front.
/// * `cull_mode` - The side that is not drawn, if there is one.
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
