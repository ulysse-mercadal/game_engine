use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::Vec3;

/// The direction of each vertex to give a thickness to the mesh. Moving vertices along
/// them moves the faces by about one meter, whatever their angles, but never moves a
/// vertex by more than five meters: sharp corners would go very far. Those without a
/// face do not move.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `takes` - Tells whether each face counts.
pub fn thickness_directions(
    mesh: &EditMesh,
    topology: &Topology,
    takes: impl Fn(u32) -> bool,
) -> Vec<Vec3> {
    const LONGEST: f32 = 5.0;
    let normals = 0..mesh.count(Domain::Face) as u32;
    let normals: Vec<_> = normals.map(|face| mesh.face_normal(face)).collect();
    let direction = |vertex| {
        let corners = topology.vertex_corners(vertex).iter();
        let corners = corners.filter(|corner| takes(topology.corner_face(**corner)));
        let corners = corners.map(|corner| {
            let normal = normals[topology.corner_face(*corner) as usize];
            (normal, corner_angle(mesh, topology, *corner))
        });
        let sum: Vec3 = corners.clone().map(|(normal, angle)| normal * angle).sum();
        let average = sum.normalize_or_zero();
        let total: f32 = corners.clone().map(|(_, angle)| angle).sum();
        let gained = corners.map(|(normal, angle)| normal.dot(average) * angle);
        let gained = gained.sum::<f32>() / total.max(f32::MIN_POSITIVE);
        average / gained.max(1.0 / LONGEST)
    };
    let vertices = 0..mesh.count(Domain::Vertex) as u32;
    vertices.map(direction).collect()
}

/// The angle between the two sides of a face that meet at a corner, in radians. 0 if
/// a side has no length.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `corner` - The corner.
///
/// # Panics
///
/// Panics if the mesh does not have this corner.
pub fn corner_angle(mesh: &EditMesh, topology: &Topology, corner: u32) -> f32 {
    let [before, after] = sides(mesh, topology, corner);
    match before.length_squared() * after.length_squared() > 0.0 {
        true => before.angle_between(after),
        false => 0.0,
    }
}

/// The place of a corner once every side of its face moved inside by a distance. Sides
/// never go past the middle of those next to them.
///
///
/// Seen from its front, a face has its inside on the left of its sides. Where the angle
/// is almost flat, the corner moves straight away from its sides, because the general
/// formula would divide by almost zero.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `corner` - The corner.
/// * `distance` - How far each side moves.
///
/// # Panics
///
/// Panics if the mesh does not have this corner.
pub fn inset_point(mesh: &EditMesh, topology: &Topology, corner: u32, distance: f32) -> Vec3 {
    let sides = sides(mesh, topology, corner);
    let [before, after] = sides.map(Vec3::normalize_or_zero);
    let sine = before.cross(after).length();
    let place = mesh.position(mesh.corner_vertex(corner));
    let normal = mesh.face_normal(topology.corner_face(corner));
    if sine < 1e-3 {
        return place + normal.cross(after) * distance;
    }
    let turn = after.cross(before).dot(normal).signum();
    let gone = 1.0 + before.dot(after);
    let longest = sides[0].length().min(sides[1].length()) / (2.0 * gone);
    let along = (distance / sine).min(longest) * turn;
    place + (before + after) * along
}

/// What goes from a corner to the one before it and to the one after it.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `corner` - The corner.
fn sides(mesh: &EditMesh, topology: &Topology, corner: u32) -> [Vec3; 2] {
    let place = |corner| mesh.position(mesh.corner_vertex(corner));
    let ends = [topology.previous(corner), topology.next(corner)];
    ends.map(|end| place(end) - place(corner))
}
