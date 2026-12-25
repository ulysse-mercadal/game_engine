//! What the type of a value and its look say about how to edit it.

use super::field::Field;
use bevy_reflect::{NamedField, TypeInfo};
use editor_api::FieldKind;
use engine_api::ecs::Value;

/// Numbers next to each other, when there are no more than this.
const MAX_VECTOR: usize = 4;

/// The path of a type, such as `glam::Vec3`. Empty if the type is unknown.
///
/// # Arguments
///
/// * `info` - The type.
pub fn path(info: Option<&TypeInfo>) -> &str {
    info.map_or("", |info| info.type_path())
}

/// Whether a value is an entity.
///
/// # Arguments
///
/// * `info` - Its type.
pub fn is_handle(info: Option<&TypeInfo>) -> bool {
    path(info).ends_with("::Entity")
}

/// Whether a field is shown as a color.
///
/// # Arguments
///
/// * `field` - The field.
pub fn is_color(field: Field) -> bool {
    field.look.is_some_and(|look| look.kind == FieldKind::Color)
}

/// The kind of the file that a field refers to. `None` if it is not a file.
///
/// # Arguments
///
/// * `field` - The field.
pub fn file_kind(field: Field) -> Option<&'static str> {
    match field.look?.kind {
        FieldKind::File(kind) => Some(kind),
        _ => None,
    }
}

/// Whether a field is the name of a layer.
///
/// # Arguments
///
/// * `field` - The field.
pub fn is_layer(field: Field) -> bool {
    field.look.is_some_and(|look| look.kind == FieldKind::Layer)
}

/// Whether a field is a scale, whose proportions can be kept.
///
/// # Arguments
///
/// * `field` - The field.
pub(super) fn is_scale(field: Field) -> bool {
    field.look.is_some_and(|look| look.kind == FieldKind::Scale)
}

/// Whether the user can add items to a value, and remove them.
///
/// # Arguments
///
/// * `info` - Its type.
pub fn is_list(info: Option<&TypeInfo>) -> bool {
    matches!(info, Some(TypeInfo::List(_)))
}

/// Whether the items fit in a single field.
///
/// # Arguments
///
/// * `items` - The items.
pub(super) fn is_vector(items: &[Value]) -> bool {
    !items.is_empty() && items.len() <= MAX_VECTOR && items.iter().all(Value::is_number)
}

/// The type of a field of a struct, or of a value of a map.
///
/// # Arguments
///
/// * `info` - The type of the struct or of the map.
/// * `name` - The name of the field.
pub fn field_type(info: Option<&'static TypeInfo>, name: &str) -> Option<&'static TypeInfo> {
    match info? {
        TypeInfo::Struct(info) => info.field(name).and_then(NamedField::type_info),
        TypeInfo::Map(info) => info.value_info(),
        _ => None,
    }
}

/// Type of an item of a list, or of a number of a vector.
///
/// The types of glam are saved as a list of numbers, all of the same type.
///
/// # Arguments
///
/// * `info` - The type of what holds it.
/// * `index` - Its place.
pub fn item_type(info: Option<&'static TypeInfo>, index: usize) -> Option<&'static TypeInfo> {
    match info? {
        TypeInfo::Struct(info) => {
            let part = info.field_at(0)?.type_info();
            item_type(part, 0).or(part)
        }
        TypeInfo::TupleStruct(info) => info.field_at(index)?.type_info(),
        TypeInfo::Tuple(info) => info.field_at(index)?.type_info(),
        TypeInfo::List(info) => info.item_info(),
        TypeInfo::Array(info) => info.item_info(),
        _ => None,
    }
}
