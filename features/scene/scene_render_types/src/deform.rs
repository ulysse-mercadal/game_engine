use crate::GpuMesh;
use engine_api::ecs::Entity;
use render_api::{ExtractContext, RenderError};
use std::collections::HashMap;
use std::sync::Arc;

engine_api::extension_point! {
    /// What changes the shape of meshes, such as bones.
    pub MeshDeformers("scene.mesh_deformers"): dyn MeshDeformer
}

/// The meshes to draw instead of those that objects name, by object then by name.
pub type DeformedMeshes = HashMap<Entity, HashMap<String, DeformedMesh>>;

#[derive(Clone)]
pub struct DeformedMesh {
    pub mesh: Arc<GpuMesh>,
    /// The new shape is inside out, compared to the mesh that it comes from.
    pub is_mirrored: bool,
}

/// Gives some objects a mesh of their own. Every pass then draws it like any other.
pub trait MeshDeformer: Send + Sync {
    /// Gives the meshes to draw instead of those of some objects. Called for each
    /// frame, before [`SceneMeshes`](crate::SceneMeshes) is updated. What it keeps from
    /// one frame to the next goes in the inputs of the context. The buffers can change
    /// without a new [`GpuMesh::revision`], but not the triangles.
    ///
    /// # Arguments
    ///
    /// * `ctx` - The world and the card.
    ///
    /// # Errors
    ///
    /// Fails if the meshes cannot be computed. Nothing is then drawn.
    fn deform(&self, ctx: &mut ExtractContext) -> Result<DeformedMeshes, RenderError>;
}
