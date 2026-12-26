use edit_mesh_types::{Domain, EditMesh};

/// How much each vertex is in a group, from 0 to 1. It is 1 everywhere if the mesh does not have the
/// group, so that something without one changes the whole mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `group` - The name of the group.
pub fn group_weights(mesh: &EditMesh, group: &str) -> Vec<f32> {
    let weights = mesh.weights();
    let group = weights.group(group);
    let vertices = 0..mesh.count(Domain::Vertex) as u32;
    let weight = |vertex| group.map_or(1.0, |group| weights.value(vertex, group));
    vertices.map(weight).collect()
}
