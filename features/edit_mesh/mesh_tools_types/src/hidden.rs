use edit_mesh_types::{Domain, EditMesh, Topology, names};

/// Puts faces away, with the edges and the vertices that only they use. Those that no face uses stay as they are, unless
/// everything is shown.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each element of the mesh.
/// * `faces` - Whether each face is put away.
///
/// # Panics
///
/// Panics if there is not a value for each face.
pub fn hide_faces(mesh: &mut EditMesh, topology: &Topology, faces: &[bool]) {
    if !faces.contains(&true) {
        for domain in [Domain::Vertex, Domain::Edge, Domain::Face] {
            mesh.remove_values(domain, names::HIDDEN);
        }
        return;
    }
    let is_left = |users: &mut dyn Iterator<Item = u32>, is_hidden: bool| {
        let mut users = users.peekable();
        match users.peek() {
            Some(_) => users.all(|face| faces[face as usize]),
            None => is_hidden,
        }
    };
    let edges = mesh.values_mut::<bool>(Domain::Edge, names::HIDDEN);
    for (edge, is_hidden) in (0..).zip(edges) {
        *is_hidden = is_left(&mut topology.edge_faces(edge), *is_hidden);
    }
    let vertices = mesh.values_mut::<bool>(Domain::Vertex, names::HIDDEN);
    for (vertex, is_hidden) in (0..).zip(vertices) {
        *is_hidden = is_left(&mut topology.vertex_faces(vertex), *is_hidden);
    }
    let own = mesh.values_mut::<bool>(Domain::Face, names::HIDDEN);
    own.copy_from_slice(faces);
}
