use crate::common::{Elements, selected_faces, with_found};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::Component;
use mesh_tools_types::FaceStrength;
use modeling_types::{Operation, OperationError};

/// Says how much the selected faces count for the modifier that weighs the normals.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.set_face_strength")]
pub struct SetFaceStrength {
    /// How much they count.
    pub strength: FaceStrength,
}

impl Operation for SetFaceStrength {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let mut mesh = mesh.clone();
        let strengths = mesh.values_mut::<i32>(Domain::Face, names::STRENGTH);
        for face in selection.elements(Domain::Face) {
            strengths[face as usize] = self.strength.number();
        }
        Ok(mesh)
    }
}

/// Selects the faces that count this much for the modifier that weighs the normals.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.select_by_strength")]
pub struct SelectByStrength {
    /// How much the faces to find count.
    pub strength: FaceStrength,
    /// Adds to what is selected.
    pub adds: bool,
}

impl Operation for SelectByStrength {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let is_found = |face| FaceStrength::of(mesh, face) == self.strength;
        Ok(with_found(mesh, Elements::Faces, self.adds, is_found))
    }
}
