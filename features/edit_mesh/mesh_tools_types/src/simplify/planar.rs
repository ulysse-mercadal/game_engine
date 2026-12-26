use super::borders::{CrossedLines, borders, shared_corners};
use crate::{EdgeMarks, FaceMerger, angle_between};
use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::Vec3;

/// Makes one face of those that are almost in the same plane, then removes the vertices that
/// are left on straight lines. Marked edges stay, and those where the material or the texture
/// coordinates change, unless they can be crossed.
///
/// # Arguments
///
/// * `mesh` - The one to change.
/// * `angle` - The largest one between two faces, in radians.
/// * `crossed` - The lines that do not stay.
/// * `takes` - Tells whether a vertex or an edge can be removed.
pub fn flatten(
    mesh: &EditMesh,
    angle: f32,
    crossed: CrossedLines,
    takes: impl Fn(Domain, u32) -> bool,
) -> EditMesh {
    let topology = Topology::new(mesh);
    let mut areas = areas(mesh);
    let mut merger = FaceMerger::new(mesh, &topology);
    let (_, corner_of) = shared_corners(mesh, &topology);
    let stays = borders(mesh, &topology, &corner_of, crossed);
    let may_go = |edge: u32| !stays[edge as usize] && takes(Domain::Edge, edge);
    for (_, edge) in flattest(&topology, &areas, stays.len() as u32) {
        let faces = topology.edge_faces(edge).map(|face| merger.owner(face));
        let mut normals = faces.map(|face| areas[face as usize]);
        let (Some(one), Some(other)) = (normals.next(), normals.next()) else {
            continue;
        };
        if angle_between(one, other) > angle {
            continue;
        }
        if let Some([kept, gone]) = merger.merge(edge, may_go) {
            areas[kept as usize] = one + other;
            areas[gone as usize] = one + other;
        }
    }
    let marks = EdgeMarks::new(mesh);
    merger.finish(|vertex, [one, other], ends| {
        let place = mesh.position(vertex);
        let [before, after] = ends.map(|end| mesh.position(end) - place);
        takes(Domain::Vertex, vertex)
            && marks.is_same(one, other)
            && angle_between(-before, after) <= angle
    })
}

/// The direction of each face, as long as twice its area.
///
/// # Arguments
///
/// * `mesh` - The one with the faces.
fn areas(mesh: &EditMesh) -> Vec<Vec3> {
    let areas = mesh.faces().map(|face| {
        let points = face.vertices().map(|vertex| mesh.position(vertex));
        edit_mesh_types::newell_normal(points)
    });
    areas.collect()
}

/// The edges between two faces with the angle between them, the flattest ones first.
///
/// # Arguments
///
/// * `topology` - The one of the mesh.
/// * `areas` - The direction of each face.
/// * `count` - How many edges there are.
fn flattest(topology: &Topology, areas: &[Vec3], count: u32) -> Vec<(f32, u32)> {
    let edges = (0..count).filter_map(|edge| {
        let mut faces = topology.edge_faces(edge).map(|face| areas[face as usize]);
        let angle = angle_between(faces.next()?, faces.next()?);
        Some((angle, edge))
    });
    let mut edges: Vec<_> = edges.collect();
    edges.sort_by(|one, other| one.0.total_cmp(&other.0).then(one.1.cmp(&other.1)));
    edges
}
