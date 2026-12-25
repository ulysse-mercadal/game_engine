//! What is known about a value that the user edits, and what differs between several of them.

use super::Options;
use super::types::item_type;
use bevy_reflect::TypeInfo;
use editor_api::FieldLook;
use editor_api::egui::Id;
use editor_api::ui_kit::{size, tr};
use engine_api::ecs::Value;
use serde_json::value::Index;

/// What is known about a value, apart from the value.
#[derive(Clone, Copy)]
pub struct Field<'a> {
    pub label: &'a str,
    pub info: Option<&'static TypeInfo>,
    /// The one of a new component.
    pub(super) default: Option<&'a Value>,
    pub look: Option<&'a FieldLook>,
    /// What differs between the values that this one stands for, see [`differences`].
    pub(super) mixed: &'a Value,
    /// Where it is remembered whether it is open.
    pub(super) fold: Id,
    pub(super) indent: f32,
    pub(super) options: &'a Options<'a>,
}

impl<'a> Field<'a> {
    /// What is known about a whole component.
    ///
    /// # Arguments
    ///
    /// * `info` - Its type, if it is known.
    /// * `default` - The one of a new component.
    /// * `mixed` - What differs between the objects, see [`differences`].
    /// * `options` - What its fields need.
    pub fn whole(
        info: Option<&'static TypeInfo>,
        default: Option<&'a Value>,
        mixed: &'a Value,
        options: &'a Options<'a>,
    ) -> Self {
        Self {
            label: tr("Value"),
            info,
            default,
            look: None,
            mixed,
            fold: options.folds,
            indent: 0.0,
            options,
        }
    }

    /// Whether another object has a value of another shape, such as another variant.
    pub fn is_unlike(self) -> bool {
        self.mixed == &Value::Bool(true)
    }

    /// Whether it stands for several values that are not the same.
    pub fn is_mixed(self) -> bool {
        !self.mixed.is_null()
    }

    /// Whether it is another value than the one of a new component.
    ///
    /// # Arguments
    ///
    /// * `value` - The value.
    pub(super) fn is_changed(self, value: &Value) -> bool {
        self.default
            .is_some_and(|default| self.is_mixed() || default != value)
    }

    /// The same place, for a value of another type.
    ///
    /// # Arguments
    ///
    /// * `info` - The type, if it is known.
    pub fn typed(self, info: Option<&'static TypeInfo>) -> Self {
        Self { info, ..self }
    }

    /// What to show when there is no value.
    ///
    /// # Arguments
    ///
    /// * `usual` - What to show if the look of the field tells nothing.
    pub(super) fn absent(self, usual: &'static str) -> &'static str {
        let own = self.look.map(|look| tr(look.absent));
        own.filter(|text| !text.is_empty()).unwrap_or(usual)
    }

    /// An item of a list.
    ///
    /// # Arguments
    ///
    /// * `index` - Its place in the list.
    /// * `label` - Its name for the user.
    pub(super) fn item(self, index: usize, label: &'a str) -> Self {
        Self {
            label,
            info: item_type(self.info, index),
            default: self.default.and_then(|default| default.get(index)),
            mixed: part(self.mixed, index),
            fold: self.fold.with(index),
            ..self
        }
    }

    /// What its content starts from.
    pub(super) fn inside(self) -> Self {
        Self {
            look: None,
            indent: self.indent + size::INDENT,
            ..self
        }
    }

    /// The same place, for the content of an option or of a variant.
    ///
    /// # Arguments
    ///
    /// * `info` - The type of the content.
    /// * `default` - The content in a new component.
    pub(super) fn content(
        self,
        info: Option<&'static TypeInfo>,
        default: Option<&'a Value>,
    ) -> Self {
        Self {
            info,
            default,
            ..self
        }
    }
}

/// What differs between a value and others, as a value of the same shape: nothing where
/// they are all the same, `true` where one of them is another value.
///
/// # Arguments
///
/// * `value` - The value.
/// * `others` - Those to compare it with.
pub fn differences(value: &Value, others: &[Value]) -> Value {
    difference(value, &others.iter().collect::<Vec<_>>())
}

/// The same as [`differences`], for a part of the values.
///
/// # Arguments
///
/// * `value` - The value.
/// * `others` - Those to compare it with.
fn difference(value: &Value, others: &[&Value]) -> Value {
    if others.iter().all(|other| *other == value) {
        return Value::Null;
    }
    match value {
        Value::Object(fields) => {
            let is_alike = |other: &&Value| {
                let other = other.as_object();
                other.is_some_and(|other| other.keys().eq(fields.keys()))
            };
            if !others.iter().all(is_alike) {
                return Value::Bool(true);
            }
            let part = |(name, value): (&String, &Value)| {
                let others: Vec<_> = others.iter().filter_map(|other| other.get(name)).collect();
                (name.clone(), difference(value, &others))
            };
            Value::Object(fields.iter().map(part).collect())
        }
        Value::Array(items) => {
            let is_alike = |other: &&Value| {
                let other = other.as_array();
                other.is_some_and(|other| other.len() == items.len())
            };
            if !others.iter().all(is_alike) {
                return Value::Bool(true);
            }
            let part = |(index, value)| {
                let others: Vec<_> = others.iter().filter_map(|other| other.get(index)).collect();
                difference(value, &others)
            };
            Value::Array(items.iter().enumerate().map(part).collect())
        }
        _ => Value::Bool(true),
    }
}

/// What differs in a part of a value.
///
/// # Arguments
///
/// * `mixed` - What differs in the whole value.
/// * `index` - The name or the index of the part.
pub(super) fn part(mixed: &Value, index: impl Index) -> &Value {
    match mixed {
        Value::Bool(_) => mixed,
        _ => mixed.get(index).unwrap_or(&Value::Null),
    }
}
