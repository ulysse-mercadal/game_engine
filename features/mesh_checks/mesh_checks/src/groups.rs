use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use modeling_types::{Findings, MeshCheck};

/// Shows how much each vertex is in a group.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "check.group_weights")]
pub struct GroupWeights {
    /// The name of the group, or nothing for the first one.
    pub group: String,
}

impl MeshCheck for GroupWeights {
    fn find(&self, mesh: &EditMesh) -> Findings {
        let weights = mesh.weights();
        let group = match self.group.is_empty() {
            true => Some(0),
            false => weights.group(&self.group),
        };
        let vertices = 0..mesh.count(Domain::Vertex) as u32;
        let weight = |vertex| group.map_or(0.0, |group| weights.value(vertex, group));
        Findings {
            domain: Domain::Vertex,
            values: vertices.map(weight).collect(),
        }
    }
}
