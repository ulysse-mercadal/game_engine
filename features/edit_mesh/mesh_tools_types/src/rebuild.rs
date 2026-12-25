use crate::{EdgeMarks, simple_loops};
use edit_mesh_types::{Domain, EditMesh, MeshBuilder, Mix};
use std::collections::HashMap;

/// Adds the edges and the faces of the source on other vertices, and returns the
/// builder. Edges and faces that lose a vertex are gone, and so are edges whose ends
/// became the same, and faces that have less than three vertices left. A face that touches
/// itself is cut there. When several edges become one, a marked one wins.
///
/// # Arguments
///
/// * `builder` - Where to add them. It already has the new vertices.
/// * `vertex` - Gives the new vertex for each one of the source, or `None` if it is removed.
/// * `keeps_face` - Tells whether to keep each face.
pub fn rebuild<'a>(
    mut builder: MeshBuilder<'a>,
    vertex: impl Fn(u32) -> Option<u32>,
    keeps_face: impl Fn(u32) -> bool,
) -> MeshBuilder<'a> {
    let mesh = builder.source();
    let marks = EdgeMarks::new(mesh);
    let mut marked: HashMap<[u32; 2], u32> = HashMap::new();
    let edges = || (0..).zip(mesh.edges());
    let new_ends = |ends: [u32; 2]| match ends.map(&vertex) {
        [Some(a), Some(b)] => Some([a.min(b), a.max(b)]),
        _ => None,
    };
    for (edge, ends) in edges().filter(|(edge, _)| marks.is_marked(*edge)) {
        if let Some(ends) = new_ends(*ends) {
            marked.entry(ends).or_insert(edge);
        }
    }
    for (edge, ends) in edges() {
        if let Some(ends) = new_ends(*ends) {
            builder.edge(ends, Mix::copy(*marked.get(&ends).unwrap_or(&edge)));
        }
    }
    for (index, face) in (0..).zip(mesh.faces()) {
        if !keeps_face(index) {
            continue;
        }
        let corners = face.vertices().zip(face.indices());
        let corners = corners.map(|(old, corner)| Some((vertex(old)?, Mix::copy(corner))));
        let corners = corners.collect::<Option<Vec<_>>>();
        for corners in simple_loops(corners.into_iter().flatten()) {
            builder.face(corners, Mix::copy(index));
        }
    }
    builder
}

/// Only some of the faces, with the edges and the vertices that they need, and the edges and the
/// vertices that had no face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `keeps` - Tells whether to keep each face.
pub fn keep_faces(mesh: &EditMesh, keeps: impl Fn(u32) -> bool) -> EditMesh {
    let mut is_used = vec![true; mesh.count(Domain::Vertex)];
    let linked = mesh.edges().iter().flatten();
    linked.for_each(|vertex| is_used[*vertex as usize] = false);
    let mut has_face = vec![false; mesh.count(Domain::Edge)];
    let mut keeps_edge = vec![false; mesh.count(Domain::Edge)];
    for (index, face) in (0..).zip(mesh.faces()) {
        let is_kept = keeps(index);
        for (vertex, edge) in face.vertices().zip(face.edges()) {
            has_face[edge as usize] = true;
            keeps_edge[edge as usize] |= is_kept;
            is_used[vertex as usize] |= is_kept;
        }
    }
    for (edge, [a, b]) in mesh.edges().iter().enumerate() {
        if !has_face[edge] {
            keeps_edge[edge] = true;
            is_used[*a as usize] = true;
            is_used[*b as usize] = true;
        }
    }
    let mut builder = MeshBuilder::new(mesh);
    let vertices = (0..).zip(&is_used);
    let vertices = vertices.map(|(vertex, is_used)| is_used.then(|| builder.copy_vertex(vertex)));
    let vertices: Vec<_> = vertices.collect();
    let place = |vertex: u32| vertices[vertex as usize].expect("it is used");
    for (edge, ends) in (0..).zip(mesh.edges()) {
        if keeps_edge[edge as usize] {
            builder.edge(ends.map(place), Mix::copy(edge));
        }
    }
    for face in (0..mesh.count(Domain::Face) as u32).filter(|face| keeps(*face)) {
        builder.copy_face(face, place);
    }
    builder.finish()
}
