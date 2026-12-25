//! Changes the shape of lines of edges.

mod chain;
mod circle;
mod curve;
mod follow;
mod patch;
mod plane;
mod smooth;

pub(crate) use chain::{Chain, chains};
pub use circle::ToCircle;
pub use plane::{Flatten, FlattenAlong};
pub use smooth::{CurveLoops, RelaxLoops, SpaceLoops};

use edit_mesh_types::EditMesh;
use glam::Vec3;
use modeling_types::OperationError;
use std::collections::BTreeMap;

/// Moves vertices to new places. One that has several goes in the middle of them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `places` - The vertices, with their new places.
/// * `strength` - How far they go, from 0 to stay to 1 for all the way.
///
/// # Errors
///
/// Fails if a place or the strength is not a number.
fn moved(
    mesh: &EditMesh,
    places: impl IntoIterator<Item = (u32, Vec3)>,
    strength: f32,
) -> Result<EditMesh, OperationError> {
    let strength = strength.clamp(0.0, 1.0);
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
        if !position.is_finite() {
            return Err(OperationError::new("a setting is not a number"));
        }
    }
    Ok(mesh)
}
