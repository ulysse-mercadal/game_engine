//! The value that a type starts from, when nothing else gives one.

use crate::numbers;
use bevy_reflect::enums::VariantInfo;
use bevy_reflect::{NamedField, TypeInfo, UnnamedField};
use editor_api::FieldLook;
use engine_api::ecs::Value;
use serde_json::Map;

/// Types inside types, further than any that is edited by hand.
const MAX_DEPTH: usize = 16;

/// The value that a type starts with, as it is saved. `None` for the types that have no
/// obvious one.
///
/// # Arguments
///
/// * `info` - The type.
pub fn first_value(info: &'static TypeInfo) -> Option<Value> {
    value_of(info, MAX_DEPTH)
}

/// A new item of a list, that starts from what the plugin wants.
///
/// # Arguments
///
/// * `info` - The type of the item.
/// * `look` - How the list is shown, with the fields of its items.
pub fn first_item(info: &'static TypeInfo, look: Option<&FieldLook>) -> Option<Value> {
    let mut item = first_value(info)?;
    for field in look.into_iter().flat_map(|look| &look.fields) {
        let Some(value) = item.get_mut(field.name) else {
            continue;
        };
        let start = match value {
            Value::Bool(_) => field.start.map(|start| Value::Bool(start != 0.0)),
            Value::Number(it) if it.is_f64() => numbers::start(field, "f32"),
            Value::Number(_) => numbers::start(field, "i64"),
            _ => None,
        };
        if let Some(start) = start {
            *value = start;
        }
    }
    Some(item)
}

/// The value that a variant of an enum starts with, with its name.
///
/// # Arguments
///
/// * `variant` - The type of the variant.
pub fn first_variant(variant: &'static VariantInfo) -> Option<Value> {
    variant_of(variant, MAX_DEPTH)
}

/// The same as [`first_value`], down to a depth.
///
/// A type of glam only gets one if its parts are simple, numbers or booleans: a matrix full
/// of zeros is of no use.
///
/// # Arguments
///
/// * `info` - The type.
/// * `depth` - How many types can still be inside each other. It stops the types that
///   contain themselves.
fn value_of(info: &'static TypeInfo, depth: usize) -> Option<Value> {
    let depth = depth.checked_sub(1)?;
    if let Some(value) = known_value(info.type_path()) {
        return Some(value);
    }
    match info {
        TypeInfo::Struct(info) if is_glam(info.type_path()) => {
            let parts = info.iter().map(|part| value_of(part.type_info()?, depth));
            let parts = parts.map(|part| part.filter(is_simple));
            parts.collect::<Option<Vec<_>>>().map(Value::from)
        }
        TypeInfo::Struct(info) => fields_of(info.iter(), depth),
        TypeInfo::TupleStruct(info) => items_of(info.iter(), depth),
        TypeInfo::Tuple(info) => items_of(info.iter(), depth),
        TypeInfo::Array(info) => {
            let item = value_of(info.item_info()?, depth)?;
            Some(vec![item; info.capacity()].into())
        }
        TypeInfo::List(_) => Some(Value::Array(Vec::new())),
        TypeInfo::Map(_) => Some(Value::Object(Map::new())),
        TypeInfo::Enum(info) if is_option(info.type_path_table().module_path()) => {
            Some(Value::Null)
        }
        TypeInfo::Enum(info) => info.iter().find_map(|variant| variant_of(variant, depth)),
        _ => None,
    }
}

/// The first value of the types that have nothing inside, and of rotations.
///
/// # Arguments
///
/// * `path` - The path of the type.
fn known_value(path: &str) -> Option<Value> {
    match path {
        "bool" => Some(false.into()),
        "f32" | "f64" => Some(0.0.into()),
        "u8" | "u16" | "u32" | "u64" | "usize" => Some(0.into()),
        "i8" | "i16" | "i32" | "i64" | "isize" => Some(0.into()),
        "alloc::string::String" => Some("".into()),
        "glam::Quat" | "glam::DQuat" => Some(vec![0.0, 0.0, 0.0, 1.0].into()),
        _ => None,
    }
}

/// Whether a type is a vector, a matrix or something else of glam.
///
/// # Arguments
///
/// * `path` - The path of the type.
fn is_glam(path: &str) -> bool {
    path.starts_with("glam::")
}

/// Whether a value is a single number or a box to check.
///
/// # Arguments
///
/// * `value` - The value.
fn is_simple(value: &Value) -> bool {
    value.is_number() || value.is_boolean()
}

/// Whether an enum is `Option`.
///
/// # Arguments
///
/// * `module` - The module that it comes from.
pub fn is_option(module: Option<&str>) -> bool {
    module == Some("core::option")
}

/// The same as [`first_variant`], down to a depth.
///
/// # Arguments
///
/// * `variant` - The type of the variant.
/// * `depth` - How many types can still be inside each other. It stops the types that
///   contain themselves.
fn variant_of(variant: &'static VariantInfo, depth: usize) -> Option<Value> {
    let content = match variant {
        VariantInfo::Unit(info) => return Some(info.name().into()),
        VariantInfo::Struct(info) => fields_of(info.iter(), depth)?,
        VariantInfo::Tuple(info) => items_of(info.iter(), depth)?,
    };
    let content = [(variant.name().to_owned(), content)];
    Some(Value::Object(content.into_iter().collect()))
}

/// The first value of each field of a struct. `None` if one of them has none.
///
/// # Arguments
///
/// * `fields` - The fields.
/// * `depth` - How many types can still be inside each other. It stops the types that
///   contain themselves.
fn fields_of(fields: impl Iterator<Item = &'static NamedField>, depth: usize) -> Option<Value> {
    let fields = fields.map(|field| {
        let value = value_of(field.type_info()?, depth)?;
        Some((field.name().to_owned(), value))
    });
    fields.collect::<Option<Map<_, _>>>().map(Value::Object)
}

/// The first value of each item of a tuple. `None` if one of them has none. A single
/// item is saved without a list around it.
///
/// # Arguments
///
/// * `items` - The items.
/// * `depth` - How many types can still be inside each other. It stops the types that
///   contain themselves.
fn items_of(items: impl Iterator<Item = &'static UnnamedField>, depth: usize) -> Option<Value> {
    let items = items.map(|item| value_of(item.type_info()?, depth));
    let mut items = items.collect::<Option<Vec<_>>>()?;
    match items.len() {
        1 => items.pop(),
        _ => Some(items.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_reflect::{Reflect, Typed};
    use glam::{Mat4, Quat, Vec3};

    #[derive(Reflect)]
    struct Wave {
        name: String,
        start: Vec3,
        turn: Quat,
        next: Option<u8>,
        shape: Shape,
        parts: Vec<Wave>,
    }

    #[derive(Reflect)]
    enum Shape {
        Ball { radius: f32 },
        Cube(Size),
        Pair(u8, u8),
        Point,
    }

    #[derive(Reflect)]
    struct Size(f32);

    fn written<T: Typed>() -> Option<String> {
        first_value(T::type_info()).map(|value| value.to_string())
    }

    #[test]
    fn an_item_starts_from_what_the_plugin_wants() {
        #[derive(Reflect)]
        struct Layer {
            weight: f32,
            speed: f32,
            repeats: bool,
        }
        let look = FieldLook::new("layers", "Layers")
            .field(FieldLook::new("weight", "Weight").starts_at(0.5))
            .field(FieldLook::new("speed", "Speed"))
            .field(FieldLook::new("repeats", "Repeats").starts_on());
        let item = first_item(Layer::type_info(), Some(&look)).unwrap();
        let expected = r#"{"repeats":true,"speed":0.0,"weight":0.5}"#;
        assert_eq!(item, serde_json::from_str::<Value>(expected).unwrap());
    }

    #[test]
    fn a_value_is_made_from_its_type() {
        let expected = r#"{"name":"","next":null,"parts":[],"shape":{"Ball":{"radius":0.0}},"start":[0.0,0.0,0.0],"turn":[0.0,0.0,0.0,1.0]}"#;
        let expected: Value = serde_json::from_str(expected).unwrap();
        assert_eq!(first_value(Wave::type_info()).unwrap(), expected);
        assert_eq!(written::<[u8; 2]>().unwrap(), "[0,0]");
        assert_eq!(written::<Mat4>(), None);
    }

    #[test]
    fn every_variant_can_be_chosen() {
        let TypeInfo::Enum(info) = Shape::type_info() else {
            panic!("it is an enum");
        };
        let all = info.iter().filter_map(first_variant);
        let all: Vec<_> = all.map(|value| value.to_string()).collect();
        let expected = [
            r#"{"Ball":{"radius":0.0}}"#,
            r#"{"Cube":0.0}"#,
            r#"{"Pair":[0,0]}"#,
            r#""Point""#,
        ];
        assert_eq!(all, expected);
    }
}
