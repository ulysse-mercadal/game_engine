//! The scene as passes see it, on the GPU.

use bytemuck::{Pod, Zeroable};
use engine_api::ecs::{Entity, Query, Resource};
use render_api::wgpu::{
    self, BindGroup, BindGroupLayout, BindGroupLayoutDescriptor, BindGroupLayoutEntry, BindingType,
    Buffer, BufferBindingType, Device, Sampler, SamplerBindingType, ShaderStages,
    TextureSampleType, TextureView, TextureViewDimension, VertexAttribute, VertexBufferLayout,
    VertexStepMode,
};
use render_api::{ExtractContext, Viewpoint};
use scene_types::{Camera, GlobalTransform, Vertex};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::Arc;

/// Where to draw from: the viewpoint that was asked for, or else the active camera.
pub fn viewpoint(ctx: &ExtractContext) -> Option<Viewpoint> {
    ctx.viewpoint
        .or_else(|| camera_viewpoint(&ctx.world.query()))
}

/// What the active camera sees: `camera_viewpoint(&world.query())`.
pub fn camera_viewpoint(cameras: &Query<(Entity, &Camera, &GlobalTransform)>) -> Option<Viewpoint> {
    let (camera, place) = Camera::active(cameras)?;
    Some(Viewpoint {
        place: place.affine,
        field_of_view: camera.field_of_view,
        near: camera.near,
    })
}

/// Objects that stand out in a view of the editor, along with their children. It is in the
/// settings of the view.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
#[resource(id = "scene.highlight")]
pub struct Highlight {
    pub selected: Vec<Entity>,
    pub hovered: Option<Entity>,
}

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
    pub uploads: Uploads,
}

/// What the batches use, by revision of the assets. The next frame takes it from here
/// instead of sending it again.
#[derive(Default)]
pub struct Uploads {
    pub meshes: HashMap<u64, Arc<GpuMesh>>,
    pub images: HashMap<ImageKey, Arc<GpuImage>>,
    pub materials: HashMap<MaterialKey, Arc<GpuMaterial>>,
}

/// Revision of an image, or 0 for a white one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageKey {
    pub revision: u64,
    /// The screen shows colors, not numbers: they are stored with more precision in
    /// the dark.
    pub is_color: bool,
}

/// Revision of a material, and its images in the order of [`material_layout`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MaterialKey {
    pub revision: u64,
    pub images: [ImageKey; IMAGE_COUNT],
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

pub struct GpuImage {
    pub view: TextureView,
    pub sampler: Sampler,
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
    pub opacity: f32,
    pub cutoff: f32,
    pub relief: f32,
    pub occlusion: f32,
}

/// Place of an object, as the three first rows of its matrix.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct InstanceData {
    pub rows: [[f32; 4]; 3],
}

/// How many images a material has.
pub const IMAGE_COUNT: usize = 5;

/// Layout of the materials: a [`MaterialUniform`], then each image followed by its
/// sampler. Passes that draw materials put it at the group 1.
pub fn material_layout(device: &Device) -> BindGroupLayout {
    let uniform = BindingType::Buffer {
        ty: BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let image = BindingType::Texture {
        sample_type: TextureSampleType::Float { filterable: true },
        view_dimension: TextureViewDimension::D2,
        multisampled: false,
    };
    let sampler = BindingType::Sampler(SamplerBindingType::Filtering);
    let images = std::iter::repeat_n([image, sampler], IMAGE_COUNT).flatten();
    let entries = (0..).zip([uniform].into_iter().chain(images));
    let entries = entries.map(|(binding, ty)| BindGroupLayoutEntry {
        binding,
        visibility: ShaderStages::FRAGMENT,
        ty,
        count: None,
    });
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("material"),
        entries: &entries.collect::<Vec<_>>(),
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
