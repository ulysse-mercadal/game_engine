use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::Vec3;
use mesh_tools_types::FaceMerger;

/// Makes one face of those that are almost in the same plane, then removes the vertices that
/// are left on straight lines. Marked edges and those between materials stay.
///
/// # Arguments
///
/// * `mesh` - The one to change.
/// * `angle` - The largest one between two faces, in radians.
pub fn flatten(mesh: &EditMesh, angle: f32) -> EditMesh {
    let topology = Topology::new(mesh);
    let mut areas = areas(mesh);
    let mut merger = FaceMerger::new(mesh, &topology);
    let stays = is_marked(mesh, &topology);
    let may_go = |edge: u32| !stays[edge as usize];
    for (_, edge) in flattest(&topology, &areas, stays.len() as u32) {
        let faces = topology.edge_faces(edge).map(|face| merger.owner(face));
        let mut normals = faces.map(|face| areas[face as usize]);
        let (Some(one), Some(other)) = (normals.next(), normals.next()) else {
            continue;
        };
        if one.angle_between(other) > angle {
            continue;
        }
        if let Some([kept, gone]) = merger.merge(edge, may_go) {
            areas[kept as usize] = one + other;
            areas[gone as usize] = one + other;
        }
    }
    merger.finish(|vertex, ends| {
        let place = mesh.position(vertex);
        let [before, after] = ends.map(|end| mesh.position(end) - place);
        (-before).angle_between(after) <= angle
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
        let angle = faces.next()?.angle_between(faces.next()?);
        Some((angle, edge))
    });
    let mut edges: Vec<_> = edges.collect();
    edges.sort_by(|one, other| one.0.total_cmp(&other.0).then(one.1.cmp(&other.1)));
    edges
}

/// Whether each edge means something to the user: they marked it, or the materials change there.
///
/// # Arguments
///
/// * `mesh` - The one with the edges.
/// * `topology` - The one of this mesh.
fn is_marked(mesh: &EditMesh, topology: &Topology) -> Vec<bool> {
    let marks = [names::SEAM, names::SHARP];
    let marks = marks.map(|name| mesh.values::<bool>(Domain::Edge, name));
    let is_marked = |edge: u32| {
        let mut marks = marks.iter().flatten();
        let mut materials = topology
            .edge_faces(edge)
            .map(|face| mesh.face_material(face));
        let first = materials.next();
        marks.any(|marks| marks[edge as usize]) || materials.any(|other| Some(other) != first)
    };
    (0..mesh.count(Domain::Edge) as u32)
        .map(is_marked)
        .collect()
}
