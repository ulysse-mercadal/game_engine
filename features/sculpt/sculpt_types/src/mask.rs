use crate::DrawnValues;
use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::{Entity, Resource};
use std::sync::Arc;

/// The mask of a mesh, with a value from 0 to 1 for each vertex.
///
/// # Arguments
///
/// * `mesh` - The mesh.
pub fn mask_of(mesh: &EditMesh) -> Vec<f32> {
    let mask = mesh.values(Domain::Vertex, names::MASK);
    mask.map_or_else(|| vec![0.0; mesh.count(Domain::Vertex)], <[f32]>::to_vec)
}

/// The mask that a view of the editor shows, for the passes that draw it. It is in the settings of the view.
#[derive(Resource, Clone, Debug)]
#[resource(id = "sculpt.shown_mask")]
pub struct ShownMask {
    pub object: Entity,
    /// How much each vertex that is drawn is kept from being sculpted, from 0 to 1.
    pub meshes: Arc<Vec<DrawnValues<f32>>>,
}
