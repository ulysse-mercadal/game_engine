use crate::{in_parallel, local_turn};
use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::{Quat, Vec3};

/// How the surface around each vertex turned between two meshes.
///
/// # Arguments
///
/// * `rest` - The first one.
/// * `now` - The second one, with the same vertices, edges and faces.
/// * `topology` - The one of both.
pub fn surface_turns(rest: &EditMesh, now: &EditMesh, topology: &Topology) -> Vec<Quat> {
    let turn = |vertex| {
        let ways = [rest, now].map(|mesh| ways(mesh, topology, vertex as u32));
        let [rest, now] = ways.map(|ways| ways.into_iter().map(Vec3::normalize_or_zero));
        local_turn(rest.zip(now).map(|(rest, now)| (rest, now, 1.0)))
    };
    in_parallel(rest.count(Domain::Vertex), turn)
}

/// The same for two meshes that are smooth now. What became very small says nothing anymore: the shapes from
/// before count more there.
///
/// # Arguments
///
/// * `smooth` - Both meshes, with the same vertices, edges and faces.
/// * `rough` - The same ones before they were smooth.
/// * `topology` - The one of all of them.
pub fn smooth_turns(
    smooth: [&EditMesh; 2],
    rough: [&EditMesh; 2],
    topology: &Topology,
) -> Vec<Quat> {
    /// How much the shapes from before count, beside what kept its size.
    const LEAST: f32 = 1e-2;
    let turn = |vertex| {
        let ways = |mesh: &EditMesh| ways(mesh, topology, vertex as u32).into_iter();
        let smooth = smooth.map(ways);
        let rough = rough.map(ways);
        let [rest, now] = smooth;
        let [rough_rest, rough_now] = rough;
        let ways = rest.zip(now).zip(rough_rest.zip(rough_now));
        let pairs = ways.flat_map(|((rest, now), (rough_rest, rough_now))| {
            let kept = |new: Vec3, old: Vec3| new.length() / old.length().max(f32::MIN_POSITIVE);
            let kept = kept(rest, rough_rest).min(kept(now, rough_now)).min(1.0);
            [(rest, now, kept), (rough_rest, rough_now, LEAST)]
        });
        local_turn(
            pairs.map(|(rest, now, weight)| {
                (rest.normalize_or_zero(), now.normalize_or_zero(), weight)
            }),
        )
    };
    in_parallel(rough[0].count(Domain::Vertex), turn)
}

/// The directions of the edges and of the faces around a vertex, as long as these are wide.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - Its topology.
/// * `vertex` - The vertex.
fn ways(mesh: &EditMesh, topology: &Topology, vertex: u32) -> Vec<Vec3> {
    let edges = topology.vertex_edges(vertex).iter();
    let edges = edges.map(|edge| {
        let [a, b] = mesh.edges()[*edge as usize];
        let other = if a == vertex { b } else { a };
        mesh.position(other) - mesh.position(vertex)
    });
    let faces = topology.vertex_faces(vertex).map(|face| {
        let normal = mesh.face_area_normal(face);
        normal.normalize_or_zero() * normal.length().sqrt()
    });
    edges.chain(faces).collect()
}
