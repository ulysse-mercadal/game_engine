use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::Vec3;

/// The angle between two directions of any length, in radians. 0 if one of them has no length.
///
/// # Arguments
///
/// * `one` - The first direction.
/// * `other` - The second one.
pub fn angle_between(one: Vec3, other: Vec3) -> f32 {
    let [one, other] = [one, other].map(|it| {
        let largest = it.abs().max_element();
        (it / largest).normalize_or_zero()
    });
    match one == Vec3::ZERO || other == Vec3::ZERO {
        true => 0.0,
        false => one.cross(other).length().atan2(one.dot(other)),
    }
}

/// Whether the surface turns more than an angle at each edge, between its two faces.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `angle` - The angle, in radians.
pub fn sharp_edges(mesh: &EditMesh, angle: f32) -> Vec<bool> {
    let topology = Topology::new(mesh);
    let edges = (0..mesh.count(Domain::Edge) as u32).map(|edge| {
        let [one, other] = *topology.edge_corners(edge) else {
            return false;
        };
        let normals = [one, other].map(|it| mesh.face_area_normal(topology.corner_face(it)));
        angle_between(normals[0], normals[1]) > angle
    });
    edges.collect()
}
