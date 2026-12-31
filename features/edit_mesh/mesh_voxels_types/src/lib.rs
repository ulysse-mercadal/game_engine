//! Makes the surface of a mesh again from small cubes.

mod cells;
mod samples;

use bevy_reflect::Reflect;
use cells::Cells;
use edit_mesh_types::{Domain, EditMesh};
use samples::Samples;

/// How a surface is made from cubes.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    /// The sides of the cubes.
    Blocks,
    /// Goes through the middle of the cubes, without corners.
    #[default]
    Smooth,
    /// Looks for the corners and the edges of the mesh.
    Sharp,
}

/// The cubes to use, and what the surface looks like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Voxels {
    pub shape: Shape,
    /// The size of a cube, in the space of the mesh.
    pub size: f32,
    /// How well corners stay sharp, from 0 to 1. Only for a sharp shape.
    pub sharpness: f32,
}

/// Why a mesh cannot be made again, for the user.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct VoxelError(&'static str);

impl VoxelError {
    /// An error for the user.
    ///
    /// # Arguments
    ///
    /// * `message` - What went wrong, in English and without a capital. The editor translates it.
    pub(crate) fn new(message: &'static str) -> Self {
        Self(message)
    }

    /// For a result with more than [`LARGEST`](edit_mesh_types::LARGEST) elements.
    pub(crate) fn too_large() -> Self {
        Self::new("the result would be too large")
    }
}

/// Makes the surface of a mesh again. Its holes are closed as well as they can be, and what is inside of it is
/// gone. The new vertices and faces have the values of the old ones where they are, but the new edges and corners have
/// none: there are no texture coordinates. What closes a hole has the values of what is the closest.
///
/// # Arguments
///
/// * `mesh` - The mesh. Without faces, it stays as it is.
/// * `voxels` - The cubes.
///
/// # Errors
///
/// Fails if the size is too small for the mesh, or too large for something to be inside.
pub fn remeshed(mesh: &EditMesh, voxels: &Voxels) -> Result<EditMesh, VoxelError> {
    if mesh.count(Domain::Face) == 0 {
        return Ok(mesh.clone());
    }
    let samples = Samples::new(mesh, voxels.size)?;
    let mesh = mesh.with_vertex_colors();
    Cells::new(&mesh, &samples, voxels).surface()
}
