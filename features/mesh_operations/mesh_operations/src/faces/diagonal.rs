use crate::common::selected_faces;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::Component;
use modeling_types::{Operation, OperationError};

/// Cuts the selected faces with four sides along the other diagonal to draw them, which changes how
/// a bent one looks. Nothing changes for a face where the other one goes outside.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.change_diagonal")]
pub struct ChangeDiagonal;

impl Operation for ChangeDiagonal {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let faces = selection.elements(Domain::Face);
        let faces: Vec<_> = faces.filter(|face| mesh.face(*face).len() == 4).collect();
        if faces.is_empty() {
            return Err(OperationError::new("select a face with four sides"));
        }
        let mut result = mesh.clone();
        let is_on_diagonal = result.values_mut::<bool>(Domain::Corner, names::DIAGONAL);
        for face in faces {
            let triangles = mesh.face_triangles(face);
            let is_first = triangles.iter().all(|sides| sides.contains(&0));
            for (side, corner) in mesh.face(face).indices().enumerate() {
                is_on_diagonal[corner as usize] = (side % 2 == 1) == is_first;
            }
        }
        Ok(result)
    }
}
