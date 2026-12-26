//! Changes the weights of a group of vertices with those of another one.

use bevy_reflect::Reflect;
use edit_mesh_types::EditMesh;
use engine_api::ecs::Component;
use engine_api::{LogicPlugin, LogicRegistrar, Manifest, export_plugin};
use mesh_tools_types::group_weights;
use modeling_types::{Modifier, ModifierError, Places, provide_modifier};

#[derive(Default)]
struct WeightMixPlugin;

export_plugin!(WeightMixPlugin);

impl LogicPlugin for WeightMixPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::new("weight_mix_modifier", env!("CARGO_PKG_VERSION")).depends_on("modeling")
    }

    fn register(&self, registrar: &mut LogicRegistrar) {
        provide_modifier::<WeightMix>(registrar);
    }
}

/// Changes the weights of a group of vertices with those of another one, for the modifiers that come after.
#[derive(Component, Reflect, Clone, Debug, PartialEq)]
#[component(id = "modifier.weight_mix")]
pub struct WeightMix {
    /// The group to change. Nothing changes if it does not exist.
    pub group: String,
    /// The other group. Without one, every vertex has the weight `other_outside`.
    pub other: String,
    /// What to do with both weights.
    pub mix: Mix,
    /// Which vertices change. They are all in the first group then.
    pub vertices: Which,
    /// The weight of the vertices that are not in the first group.
    pub outside: f32,
    /// The weight of the vertices that are not in the other group.
    pub other_outside: f32,
    /// Makes the lowest weight 0 and the highest one 1, among those that change.
    pub normalizes: bool,
    /// How far weights go to their new value, from 0 to 1.
    pub strength: f32,
    /// A third group, whose weights say how much each vertex changes. All of them change if it is empty or
    /// does not exist.
    pub mask: String,
}

/// How to make a weight from two.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mix {
    /// The other one.
    #[default]
    Replace,
    /// The sum of both.
    Add,
    /// The first one without the other.
    Subtract,
    /// One times the other.
    Multiply,
    /// The first one divided by the other. It stays the same if the other is 0.
    Divide,
    /// How far one is from the other.
    Difference,
    /// The middle of both.
    Average,
    /// The lowest of both.
    Lowest,
    /// The highest of both.
    Highest,
}

/// The vertices that change.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Which {
    /// All of them.
    All,
    /// Those of the first group.
    First,
    /// Those of the other one.
    Other,
    /// Those of at least one group.
    Any,
    /// Those of both.
    #[default]
    Both,
}

impl Default for WeightMix {
    fn default() -> Self {
        Self {
            group: String::new(),
            other: String::new(),
            mix: Mix::default(),
            vertices: Which::default(),
            outside: 0.0,
            other_outside: 0.0,
            normalizes: false,
            strength: 1.0,
            mask: String::new(),
        }
    }
}

impl Modifier for WeightMix {
    fn apply(&self, mesh: &EditMesh, _: &Places) -> Result<EditMesh, ModifierError> {
        let weights = mesh.weights();
        let Some(group) = weights.group(&self.group) else {
            return Ok(mesh.clone());
        };
        let other = weights.group(&self.other);
        let amounts = (0..).zip(group_weights(mesh, &self.mask));
        let values = amounts.map(|(vertex, amount)| {
            let old = weights.find(vertex, group);
            let other = other.and_then(|other| weights.find(vertex, other));
            match self.changes(old, other) {
                true => (true, Some(self.mixed(old, other, amount * self.strength))),
                false => (false, old),
            }
        });
        let mut values: Vec<_> = values.collect();
        if self.normalizes {
            let changed = values.iter_mut().filter(|(changes, _)| *changes);
            normalize(changed.filter_map(|(_, value)| value.as_mut()).collect());
        }
        let values: Vec<_> = values.into_iter().map(|(_, value)| value).collect();
        let mut mixed = mesh.clone();
        let weights = weights.with_group(&self.group, values);
        mixed
            .set_weights(weights)
            .map_err(|error| ModifierError::new(error.to_string()))?;
        Ok(mixed)
    }
}

impl WeightMix {
    /// Whether a vertex changes.
    ///
    /// # Arguments
    ///
    /// * `old` - Its weight, or `None` if it is not in the first group.
    /// * `other` - The one of the other group, or `None` if it is not in it.
    fn changes(&self, old: Option<f32>, other: Option<f32>) -> bool {
        match self.vertices {
            Which::All => true,
            Which::First => old.is_some(),
            Which::Other => other.is_some(),
            Which::Any => old.or(other).is_some(),
            Which::Both => old.is_some() && other.is_some(),
        }
    }

    /// The new weight of a vertex that changes.
    ///
    /// # Arguments
    ///
    /// * `old` - Its weight, or `None` if it is not in the first group.
    /// * `other` - The one of the other group, or `None` if it is not in it.
    /// * `amount` - How far it changes, from 0 to 1.
    fn mixed(&self, old: Option<f32>, other: Option<f32>, amount: f32) -> f32 {
        let start = old.unwrap_or(self.outside);
        let end = self.mix.of(start, other.unwrap_or(self.other_outside));
        let new = start + (end - start) * amount;
        match self.normalizes {
            true => new,
            false => new.clamp(0.0, 1.0),
        }
    }
}

impl Mix {
    /// The result.
    ///
    /// # Arguments
    ///
    /// * `one` - The weight of the first group.
    /// * `other` - The one of the other group.
    fn of(self, one: f32, other: f32) -> f32 {
        match self {
            Self::Replace => other,
            Self::Add => one + other,
            Self::Subtract => one - other,
            Self::Multiply => one * other,
            Self::Divide if other == 0.0 => one,
            Self::Divide => one / other,
            Self::Difference => (one - other).abs(),
            Self::Average => one.midpoint(other),
            Self::Lowest => one.min(other),
            Self::Highest => one.max(other),
        }
    }
}

/// Makes the lowest weight 0 and the highest one 1. If they are the same, they only stay in this range.
///
/// # Arguments
///
/// * `values` - The weights of the vertices that change.
fn normalize(values: Vec<&mut f32>) {
    let nothing = [f32::INFINITY, f32::NEG_INFINITY];
    let [low, high] = values
        .iter()
        .fold(nothing, |[low, high], it| [low.min(**it), high.max(**it)]);
    for value in values {
        *value = match high > low {
            true => (*value - low) / (high - low),
            false => value.clamp(0.0, 1.0),
        };
    }
}
