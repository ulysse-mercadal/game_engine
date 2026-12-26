use crate::{in_parallel, local_turn};
use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::Quat;

/// How the surface around each vertex turned between two meshes.
///
/// # Arguments
///
/// * `rest` - The first one.
/// * `now` - The second one, with the same vertices, edges and faces.
/// * `topology` - The one of both.
pub fn surface_turns(rest: &EditMesh, now: &EditMesh, topology: &Topology) -> Vec<Quat> {
    let turn = |vertex| turn(rest, now, topology, vertex as u32);
    in_parallel(rest.count(Domain::Vertex), turn)
}

/// How the surface around a vertex turned between two meshes.
///
/// # Arguments
///
/// * `rest` - The first one.
/// * `now` - The second one.
/// * `topology` - The one of both.
/// * `vertex` - The vertex.
fn turn(rest: &EditMesh, now: &EditMesh, topology: &Topology, vertex: u32) -> Quat {
    let edges = topology.vertex_edges(vertex).iter();
    let edges = edges.map(|edge| {
        let other = rest.edges()[*edge as usize];
        let other = if other[0] == vertex {
            other[1]
        } else {
            other[0]
        };
        let along =
            |mesh: &EditMesh| (mesh.position(other) - mesh.position(vertex)).normalize_or_zero();
        (along(rest), along(now), 1.0)
    });
    let faces = topology.vertex_faces(vertex);
    let faces = faces.map(|face| (rest.face_normal(face), now.face_normal(face), 1.0));
    local_turn(edges.chain(faces))
}
