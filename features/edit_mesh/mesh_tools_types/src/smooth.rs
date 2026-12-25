use edit_mesh_types::{Domain, EditMesh};
use glam::Vec3;

/// Moves each vertex towards the middle of those it is linked to, several times.
///
/// # Arguments
///
/// * `mesh` - The mesh to change.
/// * `amount` - Gives for each vertex how far it goes, from 0 to 1.
/// * `times` - How many times to do it.
pub fn smooth(mesh: &mut EditMesh, amount: impl Fn(u32) -> f32, times: u32) {
    let amounts: Vec<_> = (0..mesh.count(Domain::Vertex) as u32).map(amount).collect();
    let mut positions = mesh.positions().to_vec();
    for _ in 0..times {
        let mut sums = vec![(Vec3::ZERO, 0.0); positions.len()];
        for [a, b] in mesh.edges().iter().map(|ends| ends.map(|end| end as usize)) {
            for (vertex, other) in [(a, b), (b, a)] {
                sums[vertex].0 += positions[other];
                sums[vertex].1 += 1.0;
            }
        }
        for (position, ((sum, count), amount)) in
            positions.iter_mut().zip(sums.iter().zip(&amounts))
        {
            if *count > 0.0 {
                *position = position.lerp(*sum / *count, *amount);
            }
        }
    }
    mesh.positions_mut().copy_from_slice(&positions);
}

/// Moves each vertex towards the middle of those it is linked to, then a little further back, so
/// that the shape does not shrink.
///
/// # Arguments
///
/// * `mesh` - The mesh to change.
/// * `amount` - Gives for each vertex how far it goes, from 0 to 1.
/// * `times` - How many times to do it.
pub fn smooth_in_place(mesh: &mut EditMesh, amount: impl Fn(u32) -> f32, times: u32) {
    /// How far a vertex goes at once. More makes small bumps larger.
    const STEP: f32 = 0.5;
    /// How much further it comes back.
    const BACK: f32 = -1.0 / (1.0 / STEP - 0.1);
    for _ in 0..times {
        smooth(mesh, |vertex| amount(vertex) * STEP, 1);
        smooth(mesh, |vertex| amount(vertex) * BACK, 1);
    }
}
