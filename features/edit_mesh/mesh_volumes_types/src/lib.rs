//! Adds, removes or keeps volumes that are inside of closed meshes.

mod pieces;
mod solid;
mod sources;

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use pieces::assemble;
use solid::combine;

/// Which part of two volumes stays.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Volumes {
    /// The first one without the second one.
    #[default]
    Difference,
    /// Both together.
    Union,
    /// Where they overlap.
    Intersection,
}

/// Why two volumes cannot be combined, for the user.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct VolumeError(&'static str);

impl VolumeError {
    /// An error for the user.
    ///
    /// # Arguments
    ///
    /// * `message` - What went wrong, in English and without a capital. The editor translates it.
    pub(crate) fn new(message: &'static str) -> Self {
        Self(message)
    }
}

/// Makes one volume of two parts of a mesh. Both have to be closed. Vertices and edges without a
/// face are left out.
///
/// # Arguments
///
/// * `mesh` - The faces of the first volume, then those of the second one.
/// * `first` - How many faces the first volume has.
/// * `operation` - What to keep.
///
/// # Errors
///
/// Fails if one of the volumes is not closed, or if the result cannot be computed.
pub fn combined(mesh: &EditMesh, first: u32, operation: Volumes) -> Result<EditMesh, VolumeError> {
    Ok(assemble(mesh, &combine(mesh, first, operation)?))
}
