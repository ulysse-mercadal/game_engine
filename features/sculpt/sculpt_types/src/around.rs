//! What is around a vertex, the same way for a brush and for a filter.

use edit_mesh_types::{EditMesh, Topology};
use glam::Vec3;

/// The middle of the neighbors of a vertex, without the edges that have no face. On a border, only those along the
/// border count. `None` for a corner of the border, and for what has no neighbor.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each of its elements.
/// * `vertex` - The vertex.
/// * `places` - Where each vertex is.
pub fn middle_around(
    mesh: &EditMesh,
    topology: &Topology,
    vertex: u32,
    places: &[Vec3],
) -> Option<Vec3> {
    let mut sums = [(Vec3::ZERO, 0); 2];
    for edge in topology.vertex_edges(vertex) {
        let faces = topology.edge_faces(*edge).count();
        let (sum, count) = &mut sums[usize::from(faces == 1)];
        if faces > 0 {
            *sum += places[other_end(mesh, *edge, vertex) as usize];
            *count += 1;
        }
    }
    match sums {
        [(_, 0), (_, 0..=2)] => None,
        [(sum, count), (_, 0)] | [_, (sum, count)] => Some(sum / count as f32),
    }
}

/// The middle of the neighbors of a vertex along the border between groups. `None` if the vertex is not on it, or if it is
/// on the border of the mesh too, that keeps its shape.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - What is around each of its elements.
/// * `groups` - The group of each face.
/// * `vertex` - The vertex.
/// * `places` - Where each vertex is.
pub fn middle_along_groups(
    mesh: &EditMesh,
    topology: &Topology,
    groups: &[i32],
    vertex: u32,
    places: &[Vec3],
) -> Option<Vec3> {
    if is_on_border(topology, vertex) {
        return None;
    }
    let edges = topology.vertex_edges(vertex).iter();
    let on_border = edges.filter(|edge| {
        let mut faces = topology.edge_faces(**edge);
        let first = faces.next().map(|face| groups[face as usize]);
        faces.any(|face| Some(groups[face as usize]) != first)
    });
    let others = on_border.map(|edge| places[other_end(mesh, *edge, vertex) as usize]);
    let (sum, count) = others.fold((Vec3::ZERO, 0.0), |(sum, count), place| {
        (sum + place, count + 1.0)
    });
    (count > 0.0).then(|| sum / count)
}

/// Whether a vertex is on the border of a mesh.
///
/// # Arguments
///
/// * `topology` - What is around each element of the mesh.
/// * `vertex` - The vertex.
pub fn is_on_border(topology: &Topology, vertex: u32) -> bool {
    let mut edges = topology.vertex_edges(vertex).iter();
    edges.any(|edge| topology.edge_faces(*edge).count() == 1)
}

/// The vertex at the other end of an edge.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `edge` - The edge.
/// * `vertex` - The vertex at one end.
pub(crate) fn other_end(mesh: &EditMesh, edge: u32, vertex: u32) -> u32 {
    let [a, b] = mesh.edges()[edge as usize];
    if a == vertex { b } else { a }
}
