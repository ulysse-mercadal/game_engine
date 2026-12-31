//! The variants of an enum, and what an option has.

use super::field::{Field, part};
use super::structure::{edit_named, named_parts};
use super::types::{is_handle, is_list, is_vector, path};
use super::{Change, Edit, control, edit_field, edit_line, edit_object, note};
use crate::first_value::{first_value, first_variant};
use crate::numbers;
use bevy_reflect::enums::{EnumInfo, VariantInfo};
use bevy_reflect::{NamedField, TypeInfo, UnnamedField};
use editor_api::egui::Ui;
use editor_api::ui_kit::{check_box, choice, tr};
use engine_api::ecs::Value;

/// An option is saved as its content, or as nothing. A box tells whether there is
/// something.
///
/// If only some objects have something, or not the same, the box gives something to those that have
/// nothing.
///
/// An enum inside an option has a line of its own below, with the list of its variants.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `value` - The option.
/// * `field` - What is known about the value.
/// * `info` - The type of the option.
pub(super) fn edit_option(
    ui: &mut Ui,
    value: &mut Value,
    field: Field,
    info: &'static EnumInfo,
) -> Option<Edit> {
    let info = match info.variant("Some") {
        Some(VariantInfo::Tuple(some)) => some.field_at(0).and_then(UnnamedField::type_info),
        _ => None,
    };
    if is_handle(info) {
        return edit_line(ui, value, field, |ui, value| {
            edit_object(ui, value, field, true)
        });
    }
    let start = field.look.and_then(|look| numbers::start(look, path(info)));
    let first = start.or_else(|| info.and_then(first_value));
    let default = field.default.filter(|default| !default.is_null());
    let content = field.content(info, default);
    let is_simple = !is_group(value, info) && !matches!(info, Some(TypeInfo::Enum(_)));
    let edit = edit_line(ui, value, field, |ui, value| {
        let is_some = !value.is_null();
        let can_change = is_some || first.is_some();
        let toggle = ui.add_enabled_ui(can_change, |ui| {
            let shown = (!field.is_unlike()).then_some(is_some);
            check_box(ui, field.label, shown)
        });
        if toggle.inner && field.is_unlike() {
            if let Some(first) = first.filter(|_| !is_some) {
                *value = first;
            }
            return Some(Edit {
                change: Change::Filled,
                ..Edit::default()
            });
        }
        if toggle.inner {
            *value = first.filter(|_| !is_some).unwrap_or(Value::Null);
            return Some(Edit::default());
        }
        match (is_some, is_simple) {
            (true, true) => control(ui, value, content),
            (true, false) => None,
            (false, _) => note(ui, field.absent(tr("None"))),
        }
    });
    if value.is_null() || is_simple {
        return edit;
    }
    edit.or_else(|| {
        let content = Field {
            label: tr("Content"),
            ..content.inside()
        };
        ui.push_id("content", |ui| edit_field(ui, value, content))
            .inner
    })
}

/// Whether a value takes more than a line.
///
/// # Arguments
///
/// * `value` - The value.
/// * `info` - Its type.
pub(super) fn is_group(value: &Value, info: Option<&TypeInfo>) -> bool {
    match value {
        Value::Object(_) => true,
        Value::Array(items) => is_list(info) || !is_vector(items),
        _ => false,
    }
}

/// A variant is saved as its name, or as its name and its content.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `value` - The variant, with its content.
/// * `field` - What is known about the value.
/// * `info` - The type of the enum.
pub(super) fn edit_enum(
    ui: &mut Ui,
    value: &mut Value,
    field: Field,
    info: &'static EnumInfo,
) -> Option<Edit> {
    let current = match &*value {
        Value::String(name) => name.clone(),
        Value::Object(content) => content.keys().next().cloned().unwrap_or_default(),
        _ => String::new(),
    };
    let variants = info.iter().filter_map(|variant| {
        let first = first_variant(variant)?;
        Some((variant.name(), first))
    });
    let (names, mut firsts): (Vec<_>, Vec<_>) = variants.unzip();
    let label = |name| field.look.map_or(name, |look| look.variant_label(name));
    let labels: Vec<_> = names.into_iter().map(label).collect();
    let edit = edit_line(ui, value, field, |ui, value| {
        let shown = (field.mixed != &Value::Bool(true)).then(|| label(&current));
        let chosen = choice(ui, field.label, shown, &labels)?;
        *value = firsts.swap_remove(chosen);
        Some(Edit::default())
    });
    edit.or_else(|| {
        let content = value.as_object_mut()?.get_mut(&current)?;
        let default = field.default.and_then(|default| default.get(&current));
        let field = Field {
            mixed: part(field.mixed, &*current),
            ..field.content(None, default).inside()
        };
        let edit = edit_variant(ui, content, field, info.variant(&current)?)?;
        Some(edit.inside(&current))
    })
}

/// The fields for the content of a variant.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `content` - The content.
/// * `field` - What is known about the value.
/// * `variant` - The type of the variant.
fn edit_variant(
    ui: &mut Ui,
    content: &mut Value,
    field: Field,
    variant: &'static VariantInfo,
) -> Option<Edit> {
    match (variant, content) {
        (VariantInfo::Struct(info), Value::Object(fields)) => {
            let type_of = |name: &str| info.field(name).and_then(NamedField::type_info);
            let parts = named_parts(fields, info.field_names(), &[]);
            edit_named(ui, parts, field, &[], type_of)
        }
        (VariantInfo::Tuple(info), content) if info.field_len() == 1 => {
            let info = info.field_at(0)?.type_info();
            edit_field(
                ui,
                content,
                Field {
                    label: tr("Content"),
                    info,
                    ..field
                },
            )
        }
        (VariantInfo::Tuple(info), Value::Array(items)) => {
            let mut result = None;
            for (index, item) in items.iter_mut().enumerate() {
                let label = index.to_string();
                let item_field = Field {
                    info: info.field_at(index).and_then(UnnamedField::type_info),
                    ..field.item(index, &label)
                };
                let edit = ui.push_id(index, |ui| edit_field(ui, item, item_field));
                result = result.or(edit.inner.map(|edit| edit.inside(&label)));
            }
            result
        }
        _ => None,
    }
}
