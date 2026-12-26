//! Changes the weights of a group of vertices.

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::{Fade, group_weights};
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct WeightEditPlugin;

export_plugin!(WeightEditPlugin);

impl LogicPlugin for WeightEditPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("weight_edit_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<WeightEdit>(registrar);
    }
}

/// Changes the weights of a group of vertices, for the modifiers that come after.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.weight_edit")]
pub struct WeightEdit {
    /// The group to change. Nothing changes if it does not exist.
    pub group: String,
    /// How the weights go from 0 to 1.
    pub fade: Fade,
    /// Makes the high weights low, and the low ones high.
    pub is_inverted: bool,
    /// The weight of the vertices that are not in the group, before it changes.
    pub outside: f32,
    /// Puts vertices in the group when their new weight is not below this. None is added without it.
    pub adds_from: Option<f32>,
    /// Takes vertices out of the group when their new weight is below this. None is removed without it.
    pub removes_below: Option<f32>,
    /// How far weights go to their new value, from 0 to 1.
    pub strength: f32,
    /// Another group, whose weights say how much each vertex changes. All of them change if it is empty or
    /// does not exist.
    pub mask: String,
}

impl Default for WeightEdit {
    fn default() -> Self {
        Self {
            group: String::new(),
            fade: Fade::Linear,
            is_inverted: false,
            outside: 0.0,
            adds_from: None,
            removes_below: None,
            strength: 1.0,
            mask: String::new(),
        }
    }
}

impl Modifier for WeightEdit {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let weights = mesh.weights();
        let Some(group) = weights.group(&self.group) else {
            return Ok(mesh.clone());
        };
        let amounts = (0..).zip(group_weights(mesh, &self.mask));
        let values = amounts.map(|(vertex, amount)| {
            self.edited(weights.find(vertex, group), amount * self.strength)
        });
        let mut edited = mesh.clone();
        let weights = weights.with_group(&self.group, values);
        edited
            .set_weights(weights)
            .map_err(|error| ModifierError::new(error.to_string()))?;
        Ok(edited)
    }
}

impl WeightEdit {
    /// The new weight of a vertex, or `None` if it is not in the group.
    ///
    /// # Arguments
    ///
    /// * `old` - Its weight, or `None` if it is not in the group.
    /// * `amount` - How far it changes, from 0 to 1.
    fn edited(&self, old: Option<f32>, amount: f32) -> Option<f32> {
        let start = old.unwrap_or(self.outside);
        let end = self.fade.at(1.0 - start, 1.0);
        let end = if self.is_inverted { 1.0 - end } else { end };
        let new = (start + (end - start) * amount).clamp(0.0, 1.0);
        let is_in = match old {
            Some(_) => self.removes_below.is_none_or(|least| new >= least),
            None => self.adds_from.is_some_and(|least| new >= least),
        };
        is_in.then_some(new)
    }
}
