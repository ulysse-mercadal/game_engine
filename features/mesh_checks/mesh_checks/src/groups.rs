use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use modeling_types::{Findings, MeshCheck, OperationError};

/// Shows how much each vertex is in a group.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "check.group_weights")]
pub struct GroupWeights {
    /// The name of the group, or nothing for the first one.
    pub group: String,
}

impl MeshCheck for GroupWeights {
    fn find(&self, mesh: &EditMesh) -> Result<Findings, OperationError> {
        let weights = mesh.weights();
        let group = match self.group.is_empty() {
            true => (!weights.groups().is_empty()).then_some(0),
            false => weights.group(&self.group),
        };
        let group = group.ok_or_else(|| OperationError::new("no group has this name"))?;
        let vertices = 0..mesh.count(Domain::Vertex) as u32;
        let weight = |vertex| weights.value(vertex, group);
        Ok(Findings {
            domain: Domain::Vertex,
            values: vertices.map(weight).collect(),
        })
    }
}
