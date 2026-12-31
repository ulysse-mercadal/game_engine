//! The items of an array or of a list.

use super::field::Field;
use super::structure::fold;
use super::types::{is_handle, item_type};
use super::variants::is_group;
use super::{Change, Edit, edit_field, note};
use crate::first_value::first_item;
use crate::list_change::ListChange;
use bevy_reflect::TypeInfo;
use editor_api::egui::Ui;
use editor_api::ui_kit::{
    ItemAction, ListAction, ListItems, Property, list_buttons, next_line, size, tr, unfold,
};
use engine_api::ecs::Value;

/// Longer lists would be slow to draw at each frame.
const MAX_ITEMS: usize = 100;

/// A field for each item of an array, whose length does not change.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `items` - The items.
/// * `owner` - What is known about the array.
pub(super) fn edit_items(ui: &mut Ui, items: &mut [Value], owner: Field) -> Option<Edit> {
    if items.is_empty() {
        return note(ui, tr("Empty list"));
    }
    if items.len() > MAX_ITEMS {
        return note(ui, tr("Too many items to show them"));
    }
    let mut result = None;
    for (index, item) in items.iter_mut().enumerate() {
        let label = index.to_string();
        let field = owner.item(index, &label);
        let edit = ui.push_id(index, |ui| edit_field(ui, item, field));
        result = result.or(edit.inner.map(|edit| edit.inside(&label)));
    }
    result
}

/// A list whose items can be added, removed and moved. A new object is the first of the scene, for
/// the user to change it.
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `items` - The list.
/// * `field` - What is known about it.
/// * `summary` - What it says while it is closed. `None` if it starts open.
pub(super) fn edit_list(
    ui: &mut Ui,
    items: &mut Vec<Value>,
    field: Field,
    summary: Option<&str>,
) -> Option<Edit> {
    let title = next_line(ui, size::ROW);
    let default = field.default.and_then(Value::as_array);
    let is_changed = default.is_some_and(|default| field.is_mixed() || default != items);
    let label = match summary {
        Some(_) => field.label.to_owned(),
        None => format!("{} ({})", field.label, items.len()),
    };
    let content = |ui: &mut Ui| edit_list_items(ui, items, field);
    let title_line = fold(&label, field, summary).buttons(1 + u8::from(is_changed));
    let edit = title_line.show(ui, content).flatten();
    let info = item_type(field.info, 0);
    let first = match is_handle(info) {
        true => field.options.objects.first(),
        false => info.and_then(|info| first_item(info, field.look)),
    };
    let first = first.filter(|_| items.len() < MAX_ITEMS);
    match list_buttons(ui, title, field.label, first.is_some(), is_changed) {
        Some(ListAction::Add) => {
            unfold(ui, field.fold);
            Some(change_list(items, ListChange::Add(first?)))
        }
        Some(ListAction::Reset) => {
            items.clone_from(default?);
            Some(Edit::default())
        }
        None => edit,
    }
}

/// A line for each item of a list, which the user can move or remove. Returns what they
/// changed.
///
/// Items have no value of their own to go back to, since they move: only the list has
/// one.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `items` - The items.
/// * `list` - What is known about the list.
fn edit_list_items(ui: &mut Ui, items: &mut Vec<Value>, list: Field) -> Option<Edit> {
    if items.is_empty() {
        return list_note(ui, list, list.absent(tr("Empty list")));
    }
    if items.len() > MAX_ITEMS {
        return list_note(ui, list, tr("Too many items to show them"));
    }
    let owner = Field {
        default: None,
        look: list.look,
        ..list.inside()
    };
    let mut lines = ListItems::new(list.label, owner.indent, items.len());
    let mut result = None;
    for (index, item) in items.iter_mut().enumerate() {
        let label = index.to_string();
        let field = owner.item(index, &label);
        let height = first_line(item, field.info);
        let edit = lines.item(ui, height, |ui| edit_field(ui, item, field));
        result = result.or(edit.map(|edit| edit.inside(&label)));
    }
    let change = match lines.end(ui) {
        Some(ItemAction::Remove(index)) => ListChange::Remove(index),
        Some(ItemAction::Move { from, to }) => ListChange::Move { from, to },
        None => return result,
    };
    Some(change_list(items, change))
}

/// A text where the items would be.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `list` - What is known about the list.
/// * `text` - What to write.
fn list_note(ui: &mut Ui, list: Field, text: &str) -> Option<Edit> {
    let line = Property::new("").indent(list.inside().indent);
    line.show(ui, |ui| note(ui, text)).0
}

/// Changes a list, and tells it as an edit.
///
/// # Arguments
///
/// * `items` - The items of the list.
/// * `change` - The change.
fn change_list(items: &mut Vec<Value>, change: ListChange) -> Edit {
    change.apply(items);
    Edit {
        change: Change::List(change),
        ..Edit::default()
    }
}

/// Height of the line that a value starts with: the title of a group or a field.
///
/// # Arguments
///
/// * `value` - The value.
/// * `info` - Its type.
fn first_line(value: &Value, info: Option<&TypeInfo>) -> f32 {
    match info {
        Some(TypeInfo::Enum(_)) => size::FIELD,
        _ if is_group(value, info) => size::ROW,
        _ => size::FIELD,
    }
}
