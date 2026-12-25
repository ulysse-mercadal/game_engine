use crate::common::selected_faces;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use glam::Vec2;
use modeling_types::{Operation, OperationError};

/// Gives the texture coordinates of each corner of the selected faces to the next one: the image
/// turns inside of each face.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.rotate_uvs")]
pub struct RotateUvs {
    /// Turns the image the other way.
    pub backwards: bool,
}

impl Operation for RotateUvs {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        change_uvs(mesh, |corners| match self.backwards {
            true => corners.rotate_left(1),
            false => corners.rotate_right(1),
        })
    }
}

/// Gives the texture coordinates of the corners of the selected faces in the other order: the image
/// is seen from behind inside of each face.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.reverse_uvs")]
pub struct ReverseUvs;

impl Operation for ReverseUvs {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        change_uvs(mesh, <[Vec2]>::reverse)
    }
}

/// Changes the texture coordinates of each selected face.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `change` - What to do with those of the corners of a face, in order.
///
/// # Errors
///
/// Fails if no face is selected, or if the mesh has no texture coordinates.
fn change_uvs(mesh: &EditMesh, change: impl Fn(&mut [Vec2])) -> Result<EditMesh, OperationError> {
    let selection = selected_faces(mesh)?;
    let map = mesh.drawn_uv().map(str::to_owned);
    let map = map.ok_or_else(|| OperationError::new("the mesh has no texture coordinates"))?;
    let faces = selection.elements(Domain::Face);
    let corners: Vec<_> = faces.map(|face| mesh.face(face).indices()).collect();
    let mut mesh = mesh.clone();
    let uvs = mesh.values_mut::<Vec2>(Domain::Corner, &map);
    for corners in corners {
        change(&mut uvs[corners.start as usize..corners.end as usize]);
    }
    Ok(mesh)
}
