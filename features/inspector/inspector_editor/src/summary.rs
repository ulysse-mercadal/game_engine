//! What a closed group says about the values inside.

use crate::fields::{
    Field, choices, field_type, file_kind, is_color, is_handle, is_layer, is_list, item_type,
    named_field, path,
};
use crate::first_value::is_option;
use crate::numbers::{color_text, number_text};
use asset_editor_types::name_of;
use bevy_reflect::enums::VariantInfo;
use bevy_reflect::{TypeInfo, UnnamedField};
use editor_api::ComponentLook;
use editor_api::ui_kit::{SEPARATOR, tr};
use engine_api::ecs::Value;

/// Instead of a value that is not the same for every object.
const SEVERAL: &str = "—";
/// More items than this are only counted.
const MAX_NAMES: usize = 3;

/// A short text for a value, as its field shows it. A switch is only named when it is on. `None`
/// for what says nothing: a switch that is off, a file that is not chosen, a rotation.
///
/// # Arguments
///
/// * `value` - The value.
/// * `field` - What is known about it.
pub fn summary(value: &Value, field: Field) -> Option<String> {
    let absent = field.look.map(|look| tr(look.absent));
    let absent = absent
        .filter(|text| !text.is_empty())
        .map(ToOwned::to_owned);
    if field.is_unlike() || (field.is_mixed() && !value.is_object()) {
        return Some(SEVERAL.to_owned());
    }
    let info = content_type(field.info);
    match value {
        Value::Null => absent,
        Value::Bool(is_on) => is_on.then(|| field.label.to_owned()),
        Value::Number(number) => Some(number_text(number, path(info), field.look)),
        Value::String(text) => text_summary(text, field, info),
        Value::Array(items) if items.is_empty() => absent,
        Value::Array(items) if is_color(field) => Some(color_text(items)),
        Value::Array(_) if path(info) == "glam::Quat" => None,
        Value::Array(items) => {
            let is_short = !is_list(info) || items.len() <= MAX_NAMES;
            let info = item_type(info, 0);
            let texts = items.iter().map(|item| summary(item, field.typed(info)));
            let texts: Option<Vec<_>> = texts.collect();
            let texts = texts.filter(|_| is_short);
            Some(texts.map_or_else(|| items.len().to_string(), |texts| texts.join(", ")))
        }
        Value::Object(fields) => {
            if let (Some(TypeInfo::Enum(_)), Some(name)) = (info, fields.keys().next()) {
                return Some(variant(name, field));
            }
            let looks = field.look.map_or(&[][..], |look| &look.fields);
            let type_of = |name: &str| field_type(info, name);
            let texts = fields.iter().filter_map(|(name, value)| {
                named_field(name, field, looks, type_of, |field| summary(value, field))
            });
            Some(texts.collect::<Vec<_>>().join(SEPARATOR)).filter(|text| !text.is_empty())
        }
    }
}

/// The [values that tell the most](ComponentLook::main) about a component. A number without unit
/// comes after its name.
///
/// # Arguments
///
/// * `value` - The component.
/// * `owner` - What is known about it.
/// * `look` - How it is shown.
pub fn main_values(value: &Value, owner: Field, look: &ComponentLook) -> String {
    let type_of = |name: &str| field_type(owner.info, name);
    let texts = look.main.iter().filter_map(|name| {
        let value = value.get(name)?;
        named_field(name, owner, &look.fields, type_of, |field| {
            let text = summary(value, field)?;
            let has_unit = field.look.is_some_and(|look| !look.unit.is_empty());
            match value.is_number() && !has_unit {
                true => Some(format!("{} {text}", field.label)),
                false => Some(text),
            }
        })
    });
    texts.collect::<Vec<_>>().join(SEPARATOR)
}

/// The same, for what is saved as a text.
///
/// # Arguments
///
/// * `text` - What is saved.
/// * `field` - What is known about it.
/// * `info` - Its type, without the option around it.
fn text_summary(text: &str, field: Field, info: Option<&TypeInfo>) -> Option<String> {
    if is_layer(field) {
        return Some(scene_editor_types::layer_label(text).to_owned());
    }
    if text.is_empty() || is_handle(info) {
        return None;
    }
    if file_kind(field).is_some() {
        return Some(name_of(text).to_owned());
    }
    let chosen = choices(field).and_then(|all| all.iter().find(|(value, _)| value == text));
    if let Some((_, label)) = chosen {
        return Some(label.clone());
    }
    match info {
        Some(TypeInfo::Enum(_)) => Some(variant(text, field)),
        _ => Some(text.to_owned()),
    }
}

/// What the user reads for a variant of an enum.
///
/// # Arguments
///
/// * `name` - The one of the variant, in the code.
/// * `field` - What is known about the enum.
fn variant(name: &str, field: Field) -> String {
    let label = field.look.map_or(name, |look| look.variant_label(name));
    label.to_owned()
}

/// The type of what an option holds, or the type itself for the others.
///
/// # Arguments
///
/// * `info` - The type of a field.
fn content_type(info: Option<&'static TypeInfo>) -> Option<&'static TypeInfo> {
    match info {
        Some(TypeInfo::Enum(option)) if is_option(option.type_path_table().module_path()) => {
            match option.variant("Some") {
                Some(VariantInfo::Tuple(some)) => {
                    some.field_at(0).and_then(UnnamedField::type_info)
                }
                _ => None,
            }
        }
        info => info,
    }
}
