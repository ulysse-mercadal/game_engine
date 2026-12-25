//! What tools and the renderer know about edges and faces.

use crate::common::{selected, selected_faces};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::Component;
use modeling_types::{Gesture, Operation, OperationError};

/// Gives a value to the selected edges.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `name` - The name of the values.
/// * `value` - The value to give.
fn mark<T: edit_mesh_types::AttributeValue>(
    mesh: &EditMesh,
    name: &str,
    value: T,
) -> Result<EditMesh, OperationError> {
    let selection = selected(mesh)?;
    let mut mesh = mesh.clone();
    let values = mesh.values_mut::<T>(Domain::Edge, name);
    for edge in selection.elements(Domain::Edge) {
        values[edge as usize] = value;
    }
    Ok(mesh)
}

/// Light does not go smoothly over these edges.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.mark_sharp")]
pub struct MarkSharp {
    /// Whether to mark the selected edges, or to take the mark away.
    pub is_sharp: bool,
}

impl Default for MarkSharp {
    fn default() -> Self {
        Self { is_sharp: true }
    }
}

impl Operation for MarkSharp {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        mark(mesh, names::SHARP, self.is_sharp)
    }
}

/// Texture coordinates are cut at these edges.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.mark_seam")]
pub struct MarkSeam {
    /// Whether to mark the selected edges, or to take the mark away.
    pub is_seam: bool,
}

impl Default for MarkSeam {
    fn default() -> Self {
        Self { is_seam: true }
    }
}

impl Operation for MarkSeam {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        mark(mesh, names::SEAM, self.is_seam)
    }
}

/// How much the selected edges stay sharp when the mesh is subdivided, from 0 to 1.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.crease")]
pub struct Crease {
    /// 0 for as round as the others, 1 for sharp.
    pub amount: f32,
}

impl Operation for Crease {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        let amount = gesture.typed.unwrap_or(gesture.scale - 1.0);
        Self {
            amount: amount.clamp(0.0, 1.0),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        mark(mesh, names::CREASE, self.amount.clamp(0.0, 1.0))
    }
}

/// Whether light goes smoothly from a selected face to the next one.
#[derive(Component, Reflect, Clone, Debug, PartialEq, Eq)]
#[component(id = "mesh.shade")]
pub struct Shade {
    /// Whether the light is smooth, or each face looks flat.
    pub is_smooth: bool,
}

impl Default for Shade {
    fn default() -> Self {
        Self { is_smooth: true }
    }
}

impl Operation for Shade {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected_faces(mesh)?;
        let mut mesh = mesh.clone();
        let values = mesh.values_mut::<bool>(Domain::Face, names::SMOOTH);
        for face in selection.elements(Domain::Face) {
            values[face as usize] = self.is_smooth;
        }
        Ok(mesh)
    }
}
