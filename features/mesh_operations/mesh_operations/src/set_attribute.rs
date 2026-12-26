//! Values that the user gives to the selected elements.

use crate::common::{Elements, selected};
use bevy_reflect::Reflect;
use edit_mesh_types::{AttributeValue, Domain, EditMesh, names};
use engine_api::ecs::Component;
use glam::Vec3;
use mesh_tools_types::Selection;
use modeling_types::{Operation, OperationError};

/// The name of values that the user did not name.
const NEW: &str = "attribute";

/// A value of an element.
#[derive(Reflect, Clone, Copy, Debug, PartialEq)]
pub enum Given {
    /// Whether the element has a mark.
    Mark(bool),
    /// A number without decimals.
    Whole(i32),
    /// Any number.
    Number(f32),
    /// Three numbers.
    Vector(Vec3),
}

impl Given {
    /// Whether values with a name can be of this kind. Those that the engine reads have only one.
    ///
    /// # Arguments
    ///
    /// * `name` - The name.
    fn can_be(self, name: &str) -> bool {
        match name {
            names::SEAM | names::SHARP | names::SMOOTH => matches!(self, Self::Mark(_)),
            names::MATERIAL | names::STRENGTH => matches!(self, Self::Whole(_)),
            names::CREASE | names::BEVEL_WEIGHT | names::THICKNESS => {
                matches!(self, Self::Number(_))
            }
            _ => true,
        }
    }
}

/// Gives a value to the selected elements, for modifiers and materials to use it. The others keep
/// theirs, or get 0 if there was none.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.set_attribute")]
pub struct SetAttribute {
    /// The kind of the elements.
    pub what: Elements,
    /// The name of the values, such as `crease`, or one that the mesh does not have yet.
    pub name: String,
    /// The value.
    pub value: Given,
}

impl Default for SetAttribute {
    fn default() -> Self {
        Self {
            what: Elements::default(),
            name: NEW.to_owned(),
            value: Given::Number(1.0),
        }
    }
}

impl Operation for SetAttribute {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let selection = selected(mesh)?;
        let domain = self.what.domain();
        if !selection.list(domain).contains(&true) {
            return Err(OperationError::new("no such element is selected"));
        }
        let name = self.name.trim();
        if name.is_empty() {
            return Err(OperationError::new("the values need a name"));
        }
        if name.starts_with(names::FOR_TOOLS) {
            return Err(OperationError::new("this name is for the editor"));
        }
        if !self.value.can_be(name) {
            return Err(OperationError::new(
                "the values with this name are of another kind",
            ));
        }
        match self.value {
            Given::Mark(value) => with_value(mesh, &selection, domain, name, value),
            Given::Whole(value) => with_value(mesh, &selection, domain, name, value),
            Given::Number(value) if !value.is_finite() => Err(not_a_number()),
            Given::Number(value) => with_value(mesh, &selection, domain, name, value),
            Given::Vector(value) if !value.is_finite() => Err(not_a_number()),
            Given::Vector(value) => with_value(mesh, &selection, domain, name, value),
        }
    }
}

/// Tells that a value cannot be kept.
fn not_a_number() -> OperationError {
    OperationError::new("the value is not a number")
}

/// The mesh with a value on the selected elements.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `selection` - What is selected.
/// * `domain` - The kind of the elements.
/// * `name` - The name of the values.
/// * `value` - The value.
fn with_value<T: AttributeValue>(
    mesh: &EditMesh,
    selection: &Selection,
    domain: Domain,
    name: &str,
    value: T,
) -> Result<EditMesh, OperationError> {
    let mut attributes = mesh.attributes().iter();
    let is_known = attributes.any(|it| it.domain == domain && it.name == name);
    if is_known && mesh.values::<T>(domain, name).is_none() {
        return Err(OperationError::new(
            "the mesh has other values with this name",
        ));
    }
    let mut mesh = mesh.clone();
    mesh.keep_normals(|mesh| {
        let values = mesh.values_mut::<T>(domain, name);
        for element in selection.elements(domain) {
            values[element as usize] = value;
        }
    });
    Ok(mesh)
}
