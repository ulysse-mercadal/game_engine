//! What tools and the renderer know about edges and faces.

use crate::common::{selected, selected_faces};
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::Component;
use mesh_tools_types::sharp_edges;
use modeling_types::{Gesture, Operation, OperationError};

/// Gives a value to the selected elements.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of the elements.
/// * `name` - The name of the values.
/// * `value` - The value to give.
fn mark<T: edit_mesh_types::AttributeValue>(
    mesh: &EditMesh,
    domain: Domain,
    name: &str,
    value: T,
) -> Result<EditMesh, OperationError> {
    let selection = selected(mesh)?;
    let mut mesh = mesh.clone();
    let values = mesh.values_mut::<T>(domain, name);
    for element in selection.elements(domain) {
        values[element as usize] = value;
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
        let marked = mark(mesh, Domain::Edge, names::SHARP, self.is_sharp)?;
        let mut result = mesh.clone();
        result.keep_normals(|result| *result = marked);
        Ok(result)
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
        mark(mesh, Domain::Edge, names::SEAM, self.is_seam)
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
        Self {
            amount: amount(gesture),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let amount = self.amount.clamp(0.0, 1.0);
        mark(mesh, Domain::Edge, names::CREASE, amount)
    }
}

/// How much the selected vertices stay in place when the mesh is subdivided, from 0 to 1.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.crease_vertices")]
pub struct CreaseVertices {
    /// 0 for as round as the others, 1 for a corner.
    pub amount: f32,
}

impl Operation for CreaseVertices {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            amount: amount(gesture),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let amount = self.amount.clamp(0.0, 1.0);
        mark(mesh, Domain::Vertex, names::CREASE, amount)
    }
}

/// Makes the skin that the skin modifier puts around the selected vertices thicker or thinner.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.change_thickness")]
pub struct ChangeThickness {
    /// How many times as thick as it was.
    pub times: f32,
}

impl Default for ChangeThickness {
    fn default() -> Self {
        Self { times: 1.0 }
    }
}

impl Operation for ChangeThickness {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            times: gesture.typed.unwrap_or(gesture.scale),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        /// A skin without thickness has no inside.
        const THINNEST: f32 = 1e-3;
        if !self.times.is_finite() {
            return Err(OperationError::new("the thickness is not a number"));
        }
        let selection = selected(mesh)?;
        let mut mesh = mesh.clone();
        let values = mesh.values_mut::<f32>(Domain::Vertex, names::THICKNESS);
        let unset = values.iter_mut().filter(|value| **value <= 0.0);
        unset.for_each(|value| *value = 1.0);
        for vertex in selection.elements(Domain::Vertex) {
            let value = &mut values[vertex as usize];
            *value = (*value * self.times).max(THINNEST);
        }
        Ok(mesh)
    }
}

/// How much of the width of a bevel modifier the selected edges take, from 0 to 1.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq)]
#[component(id = "mesh.bevel_weight")]
pub struct BevelWeight {
    /// 0 for no bevel, 1 for the whole width.
    pub amount: f32,
}

impl Operation for BevelWeight {
    fn follow(&self, _: &EditMesh, gesture: &Gesture) -> Self {
        Self {
            amount: amount(gesture),
        }
    }

    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let amount = self.amount.clamp(0.0, 1.0);
        mark(mesh, Domain::Edge, names::BEVEL_WEIGHT, amount)
    }
}

/// The amount that a gesture gives, from 0 to 1: it grows with the distance to the center.
///
/// # Arguments
///
/// * `gesture` - What the user did.
fn amount(gesture: &Gesture) -> f32 {
    let amount = gesture.typed.unwrap_or(gesture.scale - 1.0);
    amount.clamp(0.0, 1.0)
}

/// Marks as sharp the selected edges where the surface turns more than an angle, and takes the
/// mark away from the others.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.sharp_by_angle")]
pub struct MarkSharpByAngle {
    /// The smallest angle between the two faces of a sharp edge, in radians.
    pub angle: f32,
    /// Leaves the edges that are already marked.
    pub keeps_marks: bool,
}

impl Default for MarkSharpByAngle {
    fn default() -> Self {
        Self {
            angle: 30_f32.to_radians(),
            keeps_marks: false,
        }
    }
}

impl Operation for MarkSharpByAngle {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let is_sharp = sharp_edges(mesh, self.angle);
        let mut result = mesh.clone();
        result.keep_normals(|result| {
            let marks = result.values_mut::<bool>(Domain::Edge, names::SHARP);
            for edge in selection.elements(Domain::Edge) {
                let mark = &mut marks[edge as usize];
                *mark = is_sharp[edge as usize] || (self.keeps_marks && *mark);
            }
        });
        Ok(result)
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
        mesh.keep_normals(|mesh| {
            let values = mesh.values_mut::<bool>(Domain::Face, names::SMOOTH);
            for face in selection.elements(Domain::Face) {
                values[face as usize] = self.is_smooth;
            }
        });
        Ok(mesh)
    }
}
