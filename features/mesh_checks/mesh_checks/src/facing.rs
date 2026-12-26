use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use mesh_tools_types::faces_to_turn;
use modeling_types::{Findings, MeshCheck};

/// Finds the faces that look inside of their shape: they cannot be seen from outside.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "check.inward_faces")]
pub struct InwardFaces;

impl MeshCheck for InwardFaces {
    fn find(&self, mesh: &EditMesh) -> Findings {
        let turns = faces_to_turn(mesh, |_| true).into_iter();
        Findings {
            domain: Domain::Face,
            values: turns.map(f32::from).collect(),
        }
    }
}
