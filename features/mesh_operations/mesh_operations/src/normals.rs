//! Where light sees that the surface looks, when the user chooses it.

mod choose;
mod mean;
mod strength;

pub use choose::{PointNormals, PointWay, ResetNormals, RotateNormals, SetNormals};
pub use mean::{AverageNormals, MergeNormals, NormalsFromFaces, SmoothNormals, SplitNormals};
pub use strength::{SelectByStrength, SetFaceStrength};

use crate::common::selected;
use edit_mesh_types::{EditMesh, Topology};
use glam::Vec3;
use mesh_tools_types::Selection;
use modeling_types::OperationError;

/// The corners that the user works on.
struct Chosen {
    topology: Topology,
    selection: Selection,
    corners: Vec<u32>,
}

impl Chosen {
    /// The [corners](Selection::corners) of what is selected.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    ///
    /// # Errors
    ///
    /// Fails if nothing that has a face is selected.
    fn of(mesh: &EditMesh) -> Result<Self, OperationError> {
        let selection = selected(mesh)?;
        let topology = Topology::new(mesh);
        let corners = selection.corners(&topology);
        match corners.is_empty() {
            true => Err(OperationError::new("nothing that has a face is selected")),
            false => Ok(Self {
                topology,
                selection,
                corners,
            }),
        }
    }

    /// The mesh with other directions at these corners.
    ///
    /// # Arguments
    ///
    /// * `mesh` - The mesh.
    /// * `normal` - Gives the direction of each corner. One without a length is for the direction of
    ///   the shape.
    fn with(&self, mesh: &EditMesh, normal: impl Fn(u32) -> Vec3) -> EditMesh {
        let mut changed = mesh.clone();
        let normals = self.corners.iter();
        let normals = normals.map(|corner| (*corner, Some(normal(*corner))));
        changed.set_normals(&self.topology, normals);
        changed
    }
}

/// Goes from a direction to another one.
///
/// # Arguments
///
/// * `from` - The first one.
/// * `to` - The other one. Nothing changes if it has no length.
/// * `strength` - How far to go, from 0 to 1.
fn between(from: Vec3, to: Vec3, strength: f32) -> Vec3 {
    let to = to.normalize_or(from);
    from.lerp(to, strength.clamp(0.0, 1.0)).normalize_or(from)
}
