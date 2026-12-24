//! Widgets for the value of any type.

use crate::numbers;
use bevy_reflect::enums::{EnumInfo, VariantInfo};
use bevy_reflect::{NamedField, TypeInfo, UnnamedField};
use editor_api::egui::{Checkbox, ComboBox, Id, Key, TextEdit, Ui};
use engine_api::ecs::Value;
use serde_json::Map;

/// Longer lists would be slow to draw at each frame.
const MAX_ITEMS: usize = 100;

/// How a value was changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Done,
    /// The mouse is held on this widget, so more changes are likely to follow.
    Dragged(Id),
}

/// Shows a saved value, whose type may be unknown, and lets the user change it.
pub fn edit(ui: &mut Ui, value: &mut Value, info: Option<&'static TypeInfo>) -> Option<Edit> {
    match info {
        Some(TypeInfo::Enum(info)) if is_option(info) => return edit_option(ui, value, info),
        Some(TypeInfo::Enum(info)) => return edit_enum(ui, value, info),
        // A type around a single value is saved like the value.
        Some(TypeInfo::TupleStruct(wrapper)) if wrapper.field_len() == 1 => {
            return edit(ui, value, item_type(info, 0));
        }
        _ => {}
    }
    match value {
        Value::Bool(checked) => done(ui.checkbox(checked, "").changed()),
        Value::Number(number) => numbers::edit(ui, number, path(info)),
        Value::String(text) if !is_handle(info) => edit_text(ui, text),
        Value::Array(items) if path(info) == "glam::Quat" && are_numbers(items) => {
            numbers::edit_rotation(ui, items)
        }
        Value::Array(items) => edit_items(ui, items, |index| item_type(info, index)),
        Value::Object(fields) => {
            let names = match info {
                Some(TypeInfo::Struct(info)) => info.field_names(),
                _ => &[],
            };
            edit_fields(ui, fields, names, |name| field_type(info, name))
        }
        // The text of an entity means nothing to edit by hand.
        Value::String(text) => {
            ui.label(&**text);
            None
        }
        Value::Null => {
            ui.label("nothing");
            None
        }
    }
}

fn done(changed: bool) -> Option<Edit> {
    changed.then_some(Edit::Done)
}

fn path(info: Option<&TypeInfo>) -> &str {
    info.map_or("", |info| info.type_path())
}

fn is_handle(info: Option<&TypeInfo>) -> bool {
    path(info).ends_with("::Entity")
}

fn field_type(info: Option<&'static TypeInfo>, name: &str) -> Option<&'static TypeInfo> {
    match info? {
        TypeInfo::Struct(info) => info.field(name).and_then(NamedField::type_info),
        TypeInfo::Map(info) => info.value_info(),
        _ => None,
    }
}

/// Type of an item of a list, or of a number of a vector.
fn item_type(info: Option<&'static TypeInfo>, index: usize) -> Option<&'static TypeInfo> {
    match info? {
        // The types of glam are saved as a list of numbers, all of the same type.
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

/// Shows fields in the order of `names`, the one of the code, then the others.
fn edit_fields(
    ui: &mut Ui,
    fields: &mut Map<String, Value>,
    names: &[&str],
    type_of: impl Fn(&str) -> Option<&'static TypeInfo>,
) -> Option<Edit> {
    let mut fields: Vec<_> = fields.iter_mut().collect();
    let position = |name: &str| names.iter().position(|known| *known == name);
    fields.sort_by_key(|(name, _)| position(name).unwrap_or(names.len()));
    let fields = fields.into_iter();
    edit_all(
        ui,
        fields.map(|(name, value)| (&**name, value, type_of(name))),
    )
}

/// Values one below the other, each with its name.
fn edit_all<'a>(
    ui: &mut Ui,
    fields: impl Iterator<Item = (&'a str, &'a mut Value, Option<&'static TypeInfo>)>,
) -> Option<Edit> {
    let mut result = None;
    for (name, value, info) in fields {
        let edited = ui.push_id(name, |ui| {
            if has_rows(value) {
                ui.label(label(name));
                ui.indent(name, |ui| edit(ui, value, info)).inner
            } else {
                ui.horizontal(|ui| {
                    ui.label(label(name));
                    edit(ui, value, info)
                })
                .inner
            }
        });
        result = result.or(edited.inner);
    }
    result
}

/// Whether a value takes more than a line.
fn has_rows(value: &Value) -> bool {
    match value {
        Value::Object(_) => true,
        Value::Array(items) => !are_numbers(items) && items.len() <= MAX_ITEMS,
        _ => false,
    }
}

fn are_numbers(items: &[Value]) -> bool {
    !items.is_empty() && items.iter().all(Value::is_number)
}

/// `field_of_view` becomes "Field of view".
fn label(name: &str) -> String {
    let text = name.replace('_', " ");
    let mut letters = text.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

fn edit_items(
    ui: &mut Ui,
    items: &mut [Value],
    type_of: impl Fn(usize) -> Option<&'static TypeInfo>,
) -> Option<Edit> {
    if items.len() > MAX_ITEMS {
        ui.label(format!("{} items, too many to show", items.len()));
        return None;
    }
    if are_numbers(items) {
        return edit_numbers(ui, items, type_of);
    }
    let names: Vec<_> = (0..items.len()).map(|index| index.to_string()).collect();
    let items = names.iter().zip(items).enumerate();
    edit_all(
        ui,
        items.map(|(index, (name, item))| (&**name, item, type_of(index))),
    )
}

/// Numbers next to each other.
fn edit_numbers(
    ui: &mut Ui,
    items: &mut [Value],
    type_of: impl Fn(usize) -> Option<&'static TypeInfo>,
) -> Option<Edit> {
    let edit_all = |ui: &mut Ui| {
        let mut result = None;
        for (index, item) in items.iter_mut().enumerate() {
            if let Value::Number(number) = item {
                let edited =
                    ui.push_id(index, |ui| numbers::edit(ui, number, path(type_of(index))));
                result = result.or(edited.inner);
            }
        }
        result
    };
    ui.horizontal_wrapped(edit_all).inner
}

/// The change is only made once the text is complete. Escape gives it up.
fn edit_text(ui: &mut Ui, text: &mut String) -> Option<Edit> {
    let id = ui.scope_id().with("text");
    let written = ui.data(|data| data.get_temp::<String>(id));
    let mut written = written.unwrap_or_else(|| text.clone());
    let response = ui.add(TextEdit::singleline(&mut written).id(id.with("widget")));
    if response.has_focus() {
        ui.data_mut(|data| data.insert_temp(id, written));
        return None;
    }
    ui.data_mut(|data| data.remove::<String>(id));
    let is_cancelled = ui.input(|input| input.key_pressed(Key::Escape));
    if response.lost_focus() && !is_cancelled && written != *text {
        *text = written;
        return Some(Edit::Done);
    }
    None
}

fn is_option(info: &EnumInfo) -> bool {
    info.type_path_table().module_path() == Some("core::option")
}

/// An option is saved as its content, or as nothing.
fn edit_option(ui: &mut Ui, value: &mut Value, info: &'static EnumInfo) -> Option<Edit> {
    let content = match info.variant("Some") {
        Some(VariantInfo::Tuple(some)) => some.field_at(0).and_then(UnnamedField::type_info),
        _ => None,
    };
    let mut is_some = !value.is_null();
    let first = content.and_then(first_value);
    ui.horizontal(|ui| {
        let can_change = is_some || first.is_some();
        let toggle = ui.add_enabled(can_change, Checkbox::without_text(&mut is_some));
        if toggle.changed() {
            *value = first.filter(|_| is_some).unwrap_or(Value::Null);
            return Some(Edit::Done);
        }
        match is_some {
            true => ui.vertical(|ui| edit(ui, value, content)).inner,
            false => {
                ui.label("nothing");
                None
            }
        }
    })
    .inner
}

/// What an option gets when it is turned on. `None` for the types that have no obvious
/// value.
fn first_value(info: &'static TypeInfo) -> Option<Value> {
    match info.type_path() {
        "bool" => Some(false.into()),
        "f32" | "f64" => Some(0.0.into()),
        "u8" | "u16" | "u32" | "u64" | "usize" => Some(0.into()),
        "i8" | "i16" | "i32" | "i64" | "isize" => Some(0.into()),
        "alloc::string::String" => Some("".into()),
        _ => None,
    }
}

/// A variant is saved as its name, or as its name and its content.
fn edit_enum(ui: &mut Ui, value: &mut Value, info: &'static EnumInfo) -> Option<Edit> {
    let current = match &*value {
        Value::String(name) => name.clone(),
        Value::Object(content) => content.keys().next().cloned().unwrap_or_default(),
        _ => {
            ui.label(value.to_string());
            return None;
        }
    };
    let mut chosen = None;
    ComboBox::from_id_salt("variant")
        .selected_text(&current)
        .show_ui(ui, |ui| {
            // The content of the others would have to be made up.
            let simple = info.iter().filter(|it| matches!(it, VariantInfo::Unit(_)));
            for variant in simple {
                let name = variant.name();
                if ui.selectable_label(name == current, name).clicked() && name != current {
                    chosen = Some(name);
                }
            }
        });
    if let Some(chosen) = chosen {
        *value = Value::String(chosen.to_owned());
        return Some(Edit::Done);
    }
    let content = value.as_object_mut()?.get_mut(&current)?;
    match (info.variant(&current)?, &mut *content) {
        (VariantInfo::Struct(info), Value::Object(fields)) => {
            let type_of = |name: &str| info.field(name).and_then(NamedField::type_info);
            edit_fields(ui, fields, info.field_names(), type_of)
        }
        (VariantInfo::Tuple(info), content) if info.field_len() == 1 => {
            edit(ui, content, info.field_at(0)?.type_info())
        }
        (VariantInfo::Tuple(info), Value::Array(items)) => {
            edit_items(ui, items, |index| info.field_at(index)?.type_info())
        }
        _ => None,
    }
}
