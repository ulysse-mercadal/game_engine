use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::Vec3;

/// Which faces must turn for all of them to look outside of their shape. Those that are not looked at do not.
/// A flat shape has no outside: its faces then look where most of them do.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `takes` - Whether to look at a face.
pub fn faces_to_turn(mesh: &EditMesh, takes: impl Fn(u32) -> bool) -> Vec<bool> {
    let topology = Topology::new(mesh);
    let count = mesh.count(Domain::Face);
    let mut turns = vec![None; count];
    for first in (0..count as u32).filter(|face| takes(*face)) {
        if turns[first as usize].is_some() {
            continue;
        }
        let part = turned_like(first, mesh, &topology, &takes, &mut turns);
        if looks_inside(mesh, &part, |face| turns[*face as usize] == Some(true)) {
            for face in part {
                turns[face as usize] = turns[face as usize].map(|turn| !turn);
            }
        }
    }
    turns.into_iter().map(|turn| turn == Some(true)).collect()
}

/// Finds which of the faces that are linked to one must turn to look the same
/// way as it, and returns all these faces, the first one included. Faces are linked by
/// edges that have exactly two sides.
///
/// # Arguments
///
/// * `first` - The face that the others follow. It is noted as not turning, but the caller can still turn the whole group.
/// * `mesh` - The mesh.
/// * `topology` - The topology of `mesh`.
/// * `takes` - Whether to look at a face.
/// * `turns` - Whether each face turns, or `None` if it is not known yet. It is filled for the faces that are returned, and those already known are left out.
fn turned_like(
    first: u32,
    mesh: &EditMesh,
    topology: &Topology,
    takes: &impl Fn(u32) -> bool,
    turns: &mut [Option<bool>],
) -> Vec<u32> {
    let mut part = vec![first];
    turns[first as usize] = Some(false);
    let mut index = 0;
    while let Some(face) = part.get(index).copied() {
        index += 1;
        for corner in mesh.face(face).indices() {
            let [a, b] = topology.edge_corners(mesh.corner_edge(corner)) else {
                continue;
            };
            let other = if *a == corner { *b } else { *a };
            let neighbor = topology.corner_face(other);
            if !takes(neighbor) || turns[neighbor as usize].is_some() {
                continue;
            }
            let agrees = mesh.corner_vertex(corner) != mesh.corner_vertex(other);
            turns[neighbor as usize] = turns[face as usize].map(|turn| turn == agrees);
            part.push(neighbor);
        }
    }
    part
}

/// Whether faces look towards the middle of their shape, on the whole. If they are all in a plane, whether
/// most of their surface is turned over.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `faces` - The faces of the shape.
/// * `is_turned` - Tells whether each face counts as turned over.
fn looks_inside(mesh: &EditMesh, faces: &[u32], is_turned: impl Fn(&u32) -> bool) -> bool {
    /// The share of the whole below which a sum is only what is lost when numbers are rounded.
    const NOTHING: f32 = 1e-5;
    let centers = faces.iter().map(|face| mesh.face_center(*face));
    let middle = centers.sum::<Vec3>() / faces.len() as f32;
    let [mut outside, mut whole, mut turned] = [0.0; 3];
    for face in faces {
        let sign = if is_turned(face) { -1.0 } else { 1.0 };
        let normal = mesh.face_area_normal(*face);
        let from_middle = mesh.face_center(*face) - middle;
        outside += sign * normal.dot(from_middle);
        whole += normal.length() * from_middle.length();
        turned -= sign * normal.length();
    }
    match outside.abs() > whole * NOTHING {
        true => outside < 0.0,
        false => turned > 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Affine3A, EulerRot, Quat};

    /// Two triangles that share an edge but look at opposite sides, and one alone.
    #[test]
    fn faces_that_are_linked_look_at_the_same_side() {
        let points = [Vec3::ZERO, Vec3::X, Vec3::Z, Vec3::new(1.0, 0.0, 1.0)];
        let faces = [vec![0, 2, 1], vec![2, 1, 3]];
        let mesh = EditMesh::new(points.to_vec(), &faces, &[]).unwrap();
        let turns = faces_to_turn(&mesh, |_| true);
        assert_ne!(turns[0], turns[1]);
        assert_eq!(faces_to_turn(&mesh, |_| false), [false, false]);
    }

    /// Three squares in a line, where the first one is turned over, however the line is turned.
    #[test]
    fn a_flat_shape_looks_where_most_of_it_does() {
        let points = (0..8).map(|index| Vec3::new((index / 2) as f32, 0.0, (index % 2) as f32));
        let faces = [vec![0, 2, 3, 1], vec![2, 3, 5, 4], vec![4, 5, 7, 6]];
        let mesh = EditMesh::new(points.collect(), &faces, &[]).unwrap();
        for angle in 0..50 {
            let turn = Quat::from_euler(EulerRot::XYZ, angle as f32, 0.7 * angle as f32, 0.3);
            let mesh = mesh.placed(Affine3A::from_quat(turn));
            assert_eq!(faces_to_turn(&mesh, |_| true), [true, false, false]);
        }
    }
}
