use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use glam::Vec2;
use std::collections::BTreeMap;

/// Transforms a whole curve, without touching its keys.
pub trait CurveModifier: Send + Sync {
    /// Stable name, saved with the curve.
    fn id(&self) -> &'static str;

    /// What the user reads, in English.
    fn label(&self) -> &'static str;

    /// What the user can choose.
    fn parameters(&self) -> &'static [Parameter];

    /// The value of the curve once it is modified.
    ///
    /// # Arguments
    ///
    /// * `curve` - The curve as it is before, with the settings.
    /// * `frame` - The frame.
    fn value(&self, curve: &ModifiedCurve, frame: f32) -> f32;
}

engine_api::extension_point! {
    /// The modifiers that curves can have.
    pub CurveModifiers("animation.curve_modifiers"): dyn CurveModifier
}

/// A setting of a modifier. All of them are saved as numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parameter {
    /// Stable name, saved with the curve.
    pub name: &'static str,
    /// What the user reads, in English.
    pub label: &'static str,
    pub default: f32,
    pub kind: ParameterKind,
    /// Rarely changed: it is in a group that starts closed.
    pub is_detail: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParameterKind {
    Number {
        lowest: f32,
        highest: f32,
    },
    /// Compared or added to what the curve moves: the user reads degrees if it is an angle.
    Value,
    /// Without decimals.
    Count {
        lowest: f32,
        highest: f32,
    },
    /// 0 or 1.
    Toggle,
    /// The position of one of these, in English.
    Choice(&'static [&'static str]),
}

/// A modifier on a curve.
#[derive(Reflect, Clone, Debug, PartialEq)]
#[reflect(Default)]
pub struct AppliedModifier {
    /// Id of the [`CurveModifier`].
    pub kind: String,
    pub is_on: bool,
    /// Those that are missing have their default value.
    pub settings: BTreeMap<String, f32>,
}

impl Default for AppliedModifier {
    fn default() -> Self {
        Self {
            kind: String::new(),
            is_on: true,
            settings: BTreeMap::new(),
        }
    }
}

/// The curve that a modifier changes.
pub struct ModifiedCurve<'a> {
    /// With the modifiers that come before.
    pub below: &'a dyn Fn(f32) -> f32,
    /// The first and the last key.
    pub ends: [Vec2; 2],
    pub(crate) parameters: &'static [Parameter],
    pub(crate) settings: &'a BTreeMap<String, f32>,
}

impl ModifiedCurve<'_> {
    /// What the user chose, or the default value of the parameter if nothing was
    /// chosen. 0 for a name that is not a parameter.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the parameter.
    pub fn setting(&self, name: &str) -> f32 {
        let default = || {
            let mut parameters = self.parameters.iter();
            let parameter = parameters.find(|parameter| parameter.name == name);
            parameter.map_or(0.0, |parameter| parameter.default)
        };
        self.settings.get(name).copied().unwrap_or_else(default)
    }

    /// Whether a parameter that is on or off is on.
    ///
    /// # Arguments
    ///
    /// * `name` - The name of the parameter.
    pub fn is_set(&self, name: &str) -> bool {
        self.setting(name) != 0.0
    }
}
