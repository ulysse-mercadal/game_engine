//! The scene as passes see it, on the GPU.

use crate::Vertex;
use bytemuck::{Pod, Zeroable};
use engine_api::ecs::Resource;
use render_api::wgpu::{
    self, BindGroup, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType,
    Buffer, BufferBindingType, Device, ShaderStages, VertexAttribute, VertexBufferLayout,
    VertexStepMode,
};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

/// Point of view. Absent if the scene has no camera.
#[derive(Resource)]
#[resource(id = "scene.view")]
pub struct SceneView {
    /// Holds a [`ViewUniform`].
    pub buffer: Buffer,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct ViewUniform {
    /// From the world to the screen. The depth goes from 1, near, to 0, far away.
    pub projection: [[f32; 4]; 4],
    pub position: [f32; 3],
    pub padding: f32,
}

/// Everything there is to draw.
#[derive(Resource)]
#[resource(id = "scene.batches")]
pub struct SceneMeshes {
    /// One [`InstanceData`] for each object.
    pub instances: Buffer,
    pub batches: Vec<Batch>,
    /// What the batches use, by revision of the asset. The next frame takes it from
    /// here instead of sending it again.
    pub meshes: HashMap<u64, Arc<GpuMesh>>,
    pub materials: HashMap<u64, Arc<GpuMaterial>>,
}

/// Objects with the same mesh and material, drawn together.
#[derive(Clone)]
pub struct Batch {
    pub mesh: Arc<GpuMesh>,
    pub material: Arc<GpuMaterial>,
    /// Which part of [`SceneMeshes::instances`].
    pub instances: Range<u32>,
    /// A negative scale turned them inside out, so the front of their triangles is on
    /// the other side.
    pub mirrored: bool,
}

pub struct GpuMesh {
    /// Holds [`Vertex`].
    pub vertices: Buffer,
    /// Holds `u32`.
    pub indices: Buffer,
    pub index_count: u32,
}

pub struct GpuMaterial {
    /// Matches [`material_layout`].
    pub group: BindGroup,
    pub double_sided: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct MaterialUniform {
    pub color: [f32; 3],
    pub roughness: f32,
    pub emission: [f32; 3],
    pub metallic: f32,
}

/// Place of an object, as the three first rows of its matrix.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct InstanceData {
    pub rows: [[f32; 4]; 3],
}

/// Layout of the materials. Passes that draw them put it at the group 1.
pub fn material_layout(device: &Device) -> BindGroupLayout {
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("material"),
        entries: &[BindGroupLayoutEntry {
            binding: 0,
            visibility: ShaderStages::VERTEX_FRAGMENT,
            ty: BindingType::Buffer {
                ty: BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

/// WGSL of `surface()`, which every pass that shades materials calls. It reads the
/// material in the group 1.
pub const SURFACE_SHADER: &str = include_str!("surface.wgsl");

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
