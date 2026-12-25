use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix, triangulate};

/// Cuts faces in triangles. The others stay as they are.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `takes` - Tells whether to cut each face.
pub fn triangulate_faces(mesh: &EditMesh, takes: impl Fn(u32) -> bool) -> EditMesh {
    let mut builder = MeshBuilder::new(mesh);
    for vertex in 0..mesh.count(Domain::Vertex) as u32 {
        builder.copy_vertex(vertex);
    }
    for (edge, ends) in (0..).zip(mesh.edges()) {
        builder.edge(*ends, Mix::copy(edge));
    }
    for (index, face) in (0..).zip(mesh.faces()) {
        if face.len() == 3 || !takes(index) {
            builder.copy_face(index, |vertex| vertex);
            continue;
        }
        let corners: Vec<_> = face.vertices().zip(face.indices()).collect();
        let points = corners.iter().map(|(vertex, _)| mesh.position(*vertex));
        for triangle in triangulate(&points.collect::<Vec<_>>()) {
            let corners = triangle.map(|side| corners[side]);
            let corners = corners.map(|(vertex, corner)| (vertex, Mix::copy(corner)));
            builder.face(corners, Mix::copy(index));
        }
    }
    builder.finish()
}
