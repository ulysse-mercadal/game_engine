use serde::{Deserialize, Serialize};

/// A number, a switch or a color that a pass reads while it draws.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Bool(bool),
    Number(f64),
    Vector(Vec<f64>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueType {
    Bool,
    Int,
    Uint,
    Float,
    Vec2,
    Vec3,
    Vec4,
}

impl ValueType {
    /// Whether a value can be given to a shader as this type without losing
    /// anything but precision.
    ///
    /// # Arguments
    ///
    /// * `value` - The value to give.
    pub fn accepts(self, value: &Value) -> bool {
        let is_whole = |number: f64, min: f64, max: f64| {
            number.fract() == 0.0 && (min..=max).contains(&number)
        };
        match (self, value) {
            (Self::Bool, Value::Bool(_)) => true,
            (Self::Int, Value::Number(n)) => is_whole(*n, i32::MIN.into(), i32::MAX.into()),
            (Self::Uint, Value::Number(n)) => is_whole(*n, 0.0, u32::MAX.into()),
            (Self::Float, Value::Number(_)) => true,
            (Self::Vec2, Value::Vector(vector)) => vector.len() == 2,
            (Self::Vec3, Value::Vector(vector)) => vector.len() == 3,
            (Self::Vec4, Value::Vector(vector)) => vector.len() == 4,
            _ => false,
        }
    }
}

/// A value that a node reads, and that the editor shows as a field.
#[derive(Clone, Debug, PartialEq)]
pub struct ValuePort {
    pub name: String,
    pub kind: ValueType,
    pub default: Value,
}

/// Where a node of a pipeline takes a value from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum ValueSource {
    /// A parameter of the pipeline, which the game can change at any time.
    Parameter {
        parameter: String,
    },
    Constant(Value),
}
