use crate::common::{agreeing_with_faces, selected_faces};
use crate::patchwork::Patchwork;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Mix};
use engine_api::ecs::Component;
use modeling_types::{Gesture, Operation, OperationError};

/// Cuts each selected face in triangles that go from its sides to a new vertex in its middle.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.poke")]
pub struct Poke {
    /// How far out of the face the new vertex is.
    pub height: f32,
    /// Makes the height follow the size of each face: 1 is the length of the side of a square
    /// with the same area.
    pub is_relative: bool,
}

impl Operation for Poke {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            height: gesture.typed.unwrap_or(gesture.away),
            ..self.clone()
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let mut patchwork = Patchwork::new(mesh);
        for face in selection.elements(Domain::Face) {
            let corners = mesh.face(face);
            let size = match self.is_relative {
                true => (mesh.face_area_normal(face).length() / 2.0).sqrt(),
                false => 1.0,
            };
            let place = mesh.face_center(face) + mesh.face_normal(face) * self.height * size;
            let center = patchwork.vertex(place, Mix::average(corners.vertices()));
            let middle = Mix::average(corners.indices());
            let around = patchwork.around(face);
            let nexts = around.iter().cycle().skip(1);
            let parts = around.iter().zip(nexts);
            let parts = parts.map(|(a, b)| vec![a.clone(), b.clone(), (center, middle.clone())]);
            patchwork.replace(face, parts.collect());
        }
        Ok(agreeing_with_faces(patchwork.finish()))
    }
}
