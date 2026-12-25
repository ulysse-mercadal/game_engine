//! Puts vertices in groups, that bones and modifiers use.

use crate::common::selected;
use bevy_reflect::Reflect;
use edit_mesh_types::{Domain, EditMesh, Weight, Weights};
use engine_api::ecs::Component;
use modeling_types::{Operation, OperationError};

/// The name of a new group, before a number.
const NEW: &str = "group";

/// Puts the selected vertices in a group.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "mesh.assign_group")]
pub struct AssignGroup {
    /// The name of the group. It is made if there is none with this name. Without a name, it is
    /// always a new one.
    pub name: String,
    /// How much they belong to the group, from 0 to 1.
    pub weight: f32,
}

impl Default for AssignGroup {
    fn default() -> Self {
        Self {
            name: String::new(),
            weight: 1.0,
        }
    }
}

impl Operation for AssignGroup {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        if !self.weight.is_finite() {
            return Err(OperationError::new("the weight is not a number"));
        }
        let mut names = mesh.weights().groups().to_vec();
        let name = match self.name.trim() {
            "" => new_name(&names),
            name => name.to_owned(),
        };
        let known = names.iter().position(|other| *other == name);
        let group = known.unwrap_or(names.len()) as u32;
        if known.is_none() {
            names.push(name);
        }
        let value = self.weight.clamp(0.0, 1.0);
        with_weights(mesh, names, |weights| {
            weights.retain(|weight| weight.group != group);
            weights.push(Weight { group, value });
        })
    }
}

/// Takes the selected vertices out of a group.
#[derive(Component, Reflect, Clone, Debug, Default, PartialEq, Eq)]
#[component(id = "mesh.leave_group")]
pub struct LeaveGroup {
    /// The name of the group. Without a name, they leave all of them.
    pub name: String,
}

impl Operation for LeaveGroup {
    fn apply(&self, mesh: &EditMesh) -> Result<EditMesh, OperationError> {
        let names = mesh.weights().groups().to_vec();
        let name = self.name.trim();
        let group = mesh.weights().group(name);
        if group.is_none() && !name.is_empty() {
            return Err(OperationError::new("no group has this name"));
        }
        with_weights(mesh, names, |weights| {
            weights.retain(|weight| group.is_some_and(|group| weight.group != group));
        })
    }
}

/// A name that no group has.
///
/// # Arguments
///
/// * `names` - The names of the groups.
fn new_name(names: &[String]) -> String {
    let numbered = (2..).map(|number| format!("{NEW} {number}"));
    let mut choices = [NEW.to_owned()].into_iter().chain(numbered);
    let choice = choices.find(|name| !names.contains(name));
    choice.unwrap_or_default()
}

/// A mesh with other weights for the selected vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `groups` - The names of the groups.
/// * `change` - Changes the weights of a vertex.
///
/// # Errors
///
/// Fails if nothing is selected.
fn with_weights(
    mesh: &EditMesh,
    groups: Vec<String>,
    change: impl Fn(&mut Vec<Weight>),
) -> Result<EditMesh, OperationError> {
    let selection = selected(mesh)?;
    let old = mesh.weights();
    let vertices = 0..mesh.count(Domain::Vertex) as u32;
    let vertices = vertices.map(|vertex| {
        let mut weights = old.of(vertex).to_vec();
        if selection.vertices[vertex as usize] {
            change(&mut weights);
        }
        weights
    });
    let weights = Weights::new(groups, vertices.collect());
    let mut mesh = mesh.clone();
    let result = weights.and_then(|weights| mesh.set_weights(weights));
    result.map_err(|error| OperationError::new(error.to_string()))?;
    Ok(mesh)
}
