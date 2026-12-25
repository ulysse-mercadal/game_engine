use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::Vec2;
use mesh_tools_types::Selection;
use modeling_types::OperationError;

/// The texture coordinates that are drawn, or the first ones that the mesh will have.
pub fn map_of(mesh: &EditMesh) -> String {
    mesh.drawn_uv().unwrap_or(names::UV).to_owned()
}

/// The faces to work on, if there are some.
pub fn selected_faces(mesh: &EditMesh) -> Result<Vec<u32>, OperationError> {
    let selection = Selection::of(mesh);
    let faces: Vec<_> = selection.elements(Domain::Face).collect();
    match faces.is_empty() {
        true => Err(OperationError::new("no face is selected")),
        false => Ok(faces),
    }
}

/// Changes the texture coordinates of the selected faces.
pub fn change(
    mesh: &EditMesh,
    change: impl FnOnce(&Topology, &mut [Vec2], &[u32]),
) -> Result<EditMesh, OperationError> {
    let faces = selected_faces(mesh)?;
    let mut changed = mesh.clone();
    let uvs = changed.values_mut(Domain::Corner, &map_of(mesh));
    change(&Topology::new(mesh), uvs, &faces);
    Ok(changed)
}
