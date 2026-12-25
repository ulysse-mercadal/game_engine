use crate::common::{agreeing, groups, selected};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::{merge, weld};
use modeling_types::{Operation, OperationError};
use std::collections::BTreeMap;

/// Makes a single vertex of those that are selected.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.merge")]
pub struct Merge {
    /// Which vertices become one, and where.
    pub place: MergeAt,
}

#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MergeAt {
    #[default]
    Center,
    /// Each group of vertices that edges link becomes one, in its middle.
    EachPart,
}

impl Operation for Merge {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let mut parts: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        let edges = selection.elements(Domain::Edge);
        let edges = edges.map(|edge| mesh.edges()[edge as usize]);
        let part = match self.place {
            MergeAt::Center => vec![0; mesh.count(Domain::Vertex)],
            MergeAt::EachPart => groups(mesh.count(Domain::Vertex), edges),
        };
        for vertex in selection.elements(Domain::Vertex) {
            parts.entry(part[vertex as usize]).or_default().push(vertex);
        }
        let parts = parts.into_values().filter(|vertices| vertices.len() > 1);
        let parts = parts.map(|vertices| {
            let sum: Vec3 = vertices.iter().map(|vertex| mesh.position(*vertex)).sum();
            let middle = sum / vertices.len() as f32;
            (vertices, middle)
        });
        let parts: Vec<_> = parts.collect();
        if parts.is_empty() {
            return Err(OperationError::new("select at least two vertices"));
        }
        Ok(agreeing(merge(mesh, &parts)))
    }
}

/// Merges the selected vertices that are at the same place.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.merge_close")]
pub struct MergeClose {
    /// How close they have to be, in meters.
    pub distance: f32,
}

impl Default for MergeClose {
    fn default() -> Self {
        Self { distance: 0.0001 }
    }
}

impl Operation for MergeClose {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let is_selected = |vertex| selection.vertices[vertex as usize];
        Ok(agreeing(weld(mesh, self.distance.max(0.0), is_selected)))
    }
}
