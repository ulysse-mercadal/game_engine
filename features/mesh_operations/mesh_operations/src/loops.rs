//! Changes the shape of lines of edges.

mod chain;
mod circle;
mod curve;
mod plane;
mod smooth;

pub use circle::ToCircle;
pub use plane::{Flatten, FlattenAlong};
pub use smooth::{CurveLoops, RelaxLoops, SpaceLoops};

use edit_mesh_types::EditMesh;
use glam::Vec3;
use std::collections::BTreeMap;

/// Moves vertices to new places. One that has several goes in the middle of them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `places` - The vertices, with their new places.
/// * `strength` - How far they go, from 0 to stay to 1 for all the way.
fn moved(
    mesh: &EditMesh,
    places: impl IntoIterator<Item = (u32, Vec3)>,
    strength: f32,
) -> EditMesh {
    let mut sums: BTreeMap<u32, (Vec3, f32)> = BTreeMap::new();
    for (vertex, place) in places {
        let (sum, count) = sums.entry(vertex).or_default();
        *sum += place;
        *count += 1.0;
    }
    let mut mesh = mesh.clone();
    let positions = mesh.positions_mut();
    for (vertex, (sum, count)) in sums {
        let position = &mut positions[vertex as usize];
        *position = position.lerp(sum / count, strength);
    }
    mesh
}
