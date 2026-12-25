use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::Vec3;

/// Moving each vertex along its direction moves the faces around it by about one meter, whatever
/// their angles. Vertices without a face do not move.
pub fn thickness_directions(mesh: &EditMesh, topology: &Topology) -> Vec<Vec3> {
    // Sharp corners would go very far.
    const LONGEST: f32 = 5.0;
    let normals = 0..mesh.count(Domain::Face) as u32;
    let normals: Vec<_> = normals.map(|face| mesh.face_normal(face)).collect();
    let direction = |vertex| {
        let corners = topology.vertex_corners(vertex).iter();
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

/// Between the two sides of a face that meet at a corner, in radians. 0 if one has no length.
pub fn corner_angle(mesh: &EditMesh, topology: &Topology, corner: u32) -> f32 {
    let [before, after] = sides(mesh, topology, corner);
    match before.length_squared() * after.length_squared() > 0.0 {
        true => before.angle_between(after),
        false => 0.0,
    }
}

/// The place of a corner once every side of its face moved inside by a distance. Sides never go
/// past the middle of those next to them.
pub fn inset_point(mesh: &EditMesh, topology: &Topology, corner: u32, distance: f32) -> Vec3 {
    let sides = sides(mesh, topology, corner);
    let [before, after] = sides.map(Vec3::normalize_or_zero);
    let sine = before.cross(after).length();
    let place = mesh.position(mesh.corner_vertex(corner));
    let normal = mesh.face_normal(topology.corner_face(corner));
    // The face goes around its inside on the left.
    if sine < 1e-3 {
        return place + normal.cross(after) * distance;
    }
    let turn = after.cross(before).dot(normal).signum();
    // Close to a flat angle, the corner almost only goes away from its sides.
    let gone = 1.0 + before.dot(after);
    let longest = sides[0].length().min(sides[1].length()) / (2.0 * gone);
    let along = (distance / sine).min(longest) * turn;
    place + (before + after) * along
}

/// From a corner to the one before it and to the one after it.
fn sides(mesh: &EditMesh, topology: &Topology, corner: u32) -> [Vec3; 2] {
    let place = |corner| mesh.position(mesh.corner_vertex(corner));
    let ends = [topology.previous(corner), topology.next(corner)];
    ends.map(|end| place(end) - place(corner))
}
