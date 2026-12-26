use edit_mesh_types::{EditMesh, names};

/// The name of the texture coordinates that a user means.
///
/// # Arguments
///
/// * `mesh` - The mesh that has them, or will.
/// * `name` - Their name. If it is empty, they are the ones that are drawn.
pub fn uv_map(mesh: &EditMesh, name: &str) -> String {
    let drawn = || mesh.drawn_uv().unwrap_or(names::UV);
    match name.is_empty() {
        true => drawn().to_owned(),
        false => name.to_owned(),
    }
}
