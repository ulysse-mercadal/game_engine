//! The scene as passes see it, on the GPU.

mod compression;
mod copy;
mod deform;
mod frustum;
mod levels;
mod material;
mod meshes;
mod occluder;
mod pass;
mod view;

pub use compression::Compression;
pub use copy::CopyImage;
pub use deform::{DeformedMesh, DeformedMeshes, MeshDeformer, MeshDeformers};
pub use frustum::{Frustum, join};
pub use levels::{Detail, Level, Levels, Sharpness};
pub use material::{
    GpuImage, GpuMaterial, IMAGE_COUNT, ImageKey, ImageRole, MaterialKey, MaterialUniform,
    SURFACE_SHADER, material_layout,
};
pub use meshes::{Batch, GpuMesh, InstanceData, SceneMeshes, Sphere, Uploads};
pub use occluder::{Occluder, Occlusion};
pub use pass::{MESH_SHADER, MeshPass, MeshPipelines, VERTEX_BUFFERS, closest_depth};
pub use view::{
    Highlight, OpaqueView, SceneView, VIEW_SHADER, ViewUniform, camera_viewpoint, viewpoint,
    visible_layers,
};
