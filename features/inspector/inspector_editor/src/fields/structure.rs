//! The fields of a structure, in the order of the code, with those that show together.

use super::field::{Field, part};
use super::types::field_type;
use super::{Change, Edit, edit_field, edit_line};
use crate::summary::summary;
use bevy_reflect::TypeInfo;
use editor_api::egui::Ui;
use editor_api::ui_kit::{Fold, SEPARATOR, axis_toggles, size, tr};
use editor_api::{FieldGroup, FieldLook, GroupKind};
use engine_api::ecs::Value;
use serde_json::Map;

/// Shows fields in the order of the code, then the others.
///
/// # Arguments
///
/// * `ui` - Where they are drawn.
/// * `fields` - The values, by name.
/// * `owner` - What is known about the structure.
/// * `looks` - Those of its fields.
/// * `groups` - The fields that show together.
pub(super) fn edit_fields(
    ui: &mut Ui,
    fields: &mut Map<String, Value>,
    owner: Field,
    looks: &[FieldLook],
    groups: &[FieldGroup],
) -> Option<Edit> {
    let names = match owner.info {
        Some(TypeInfo::Struct(info)) => info.field_names(),
        _ => &[],
    };
    let type_of = |name: &str| field_type(owner.info, name);
    let is_shown = |name: &str| !looks.iter().any(|look| look.is_hidden && look.name == name);
    let fields = fields.iter_mut().filter(|(name, _)| is_shown(name));
    let parts = named_parts(fields, names, groups);
    edit_named(ui, parts, owner, looks, type_of)
}

/// A field, or several of them together.
pub(super) enum Part<'a> {
    Field(&'a str, &'a mut Value),
    Group(FieldGroup, Vec<(&'a str, &'a mut Value)>),
}

/// Sorts the fields in the order of the code, then the others. A group is where its last field
/// would be.
///
/// # Arguments
///
/// * `fields` - The values, by name.
/// * `names` - Those of the fields, in the order of the code.
/// * `groups` - Those that show together.
pub(super) fn named_parts<'a>(
    fields: impl IntoIterator<Item = (&'a String, &'a mut Value)>,
    names: &[&str],
    groups: &[FieldGroup],
) -> Vec<Part<'a>> {
    let position = |name: &str| names.iter().position(|known| *known == name);
    let position = |name: &str| position(name).unwrap_or(names.len());
    let mut waiting: Vec<_> = groups.iter().map(|group| (group, Vec::new())).collect();
    let mut parts = Vec::new();
    for (name, value) in fields {
        let place = position(name);
        let group = |(group, _): &&mut (&FieldGroup, Vec<_>)| group.fields.contains(&&**name);
        match waiting.iter_mut().find(group) {
            Some((_, inside)) => inside.push((place, &**name, value)),
            None => parts.push((place, Part::Field(name, value))),
        }
    }
    for (group, mut inside) in waiting {
        inside.sort_by_key(|(place, ..)| *place);
        let Some((last, ..)) = inside.last() else {
            continue;
        };
        let last = *last;
        let inside = inside.into_iter().map(|(_, name, value)| (name, value));
        parts.push((last, Part::Group(*group, inside.collect())));
    }
    parts.sort_by_key(|(place, _)| *place);
    parts.into_iter().map(|(_, part)| part).collect()
}

/// Shows fields and groups, in this order.
///
/// # Arguments
///
/// * `ui` - Where they are drawn.
/// * `parts` - The values, sorted.
/// * `owner` - What is known about the structure.
/// * `looks` - Those of its fields.
/// * `type_of` - Gives the type of a field.
pub(super) fn edit_named(
    ui: &mut Ui,
    parts: Vec<Part>,
    owner: Field,
    looks: &[FieldLook],
    type_of: impl Fn(&str) -> Option<&'static TypeInfo>,
) -> Option<Edit> {
    let edit_one = |ui: &mut Ui, name: &str, value: &mut Value, indent| {
        named_field(name, owner, looks, &type_of, |field| {
            let field = Field { indent, ..field };
            let edit = ui.push_id(name, |ui| edit_field(ui, value, field));
            edit.inner.map(|edit| edit.inside(name))
        })
    };
    let mut result = None;
    for part in parts {
        let edit = match part {
            Part::Field(name, value) => edit_one(ui, name, value, owner.indent),
            Part::Group(group, mut fields)
                if group.kind == GroupKind::Axes && has_axes(&fields) =>
            {
                let axis = |name: &str| group.fields.iter().position(|field| *field == name);
                fields.sort_by_key(|(name, _)| axis(name));
                edit_axes(ui, &mut fields, owner, tr(group.label))
            }
            Part::Group(FieldGroup { label: title, .. }, fields) => {
                let texts = fields.iter().filter_map(|(name, value)| {
                    named_field(name, owner, looks, &type_of, |field| summary(value, field))
                });
                let texts = texts.collect::<Vec<_>>().join(SEPARATOR);
                let id = owner.fold.with(("group", title));
                let title = Fold::new(id, tr(title)).indent(owner.indent);
                let content = |ui: &mut Ui| {
                    let indent = owner.indent + size::INDENT;
                    let edits = fields.into_iter();
                    let edits = edits.map(|(name, value)| edit_one(ui, name, value, indent));
                    edits.fold(None, Option::or)
                };
                title.closed(&texts).show(ui, content).flatten()
            }
        };
        result = result.or(edit);
    }
    result
}

/// Whether fields are a switch for each axis.
///
/// # Arguments
///
/// * `fields` - The values, by name.
fn has_axes(fields: &[(&str, &mut Value)]) -> bool {
    fields.len() == 3 && fields.iter().all(|(_, value)| value.is_boolean())
}

/// Shows three switches as a single field, with a letter for each axis. A click only changes one of
/// them, and the arrow resets the three together.
///
/// # Arguments
///
/// * `ui` - Where they are drawn.
/// * `fields` - The switches for X, Y and Z, by name.
/// * `owner` - What is known about the structure that has them.
/// * `label` - What the user reads before the field.
fn edit_axes(
    ui: &mut Ui,
    fields: &mut [(&str, &mut Value)],
    owner: Field,
    label: &str,
) -> Option<Edit> {
    let names: Vec<_> = fields.iter().map(|(name, _)| (*name).to_owned()).collect();
    let before = fields
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (**value).clone()));
    let mut together = Value::Object(before.collect());
    let default = owner.default.map(|default| {
        let usual = names.iter();
        let usual = usual.map(|name| (name.clone(), part(default, name).clone()));
        Value::Object(usual.collect())
    });
    let is_mixed = |axis: usize| !part(owner.mixed, &names[axis]).is_null();
    let mixed = (0..names.len()).any(is_mixed);
    let mixed = if mixed {
        Value::Bool(true)
    } else {
        Value::Null
    };
    let field = Field {
        label,
        info: None,
        default: default.as_ref(),
        look: None,
        mixed: &mixed,
        ..owner
    };
    let mut clicked = None;
    edit_line(ui, &mut together, field, |ui, value| {
        let is_on = |axis: usize| {
            let is_on = value[&names[axis]] == Value::Bool(true);
            (!is_mixed(axis)).then_some(is_on)
        };
        let axis = axis_toggles(ui, label, std::array::from_fn(is_on))?;
        value[&names[axis]] = Value::Bool(is_on(axis) != Some(true));
        clicked = Some(axis);
        Some(Edit::default())
    })?;
    for (name, value) in fields {
        **value = together[&**name].take();
    }
    let changed = match clicked {
        Some(axis) => vec![names[axis].clone()],
        None => names,
    };
    Some(Edit {
        change: Change::Fields(changed),
        ..Edit::default()
    })
}

/// Finds what is known about a field of a structure.
///
/// # Arguments
///
/// * `name` - The one of the field, in the code.
/// * `owner` - The structure.
/// * `looks` - Those of its fields.
/// * `type_of` - Gives the type of a field.
/// * `then` - What to do with it.
pub fn named_field<R>(
    name: &str,
    owner: Field,
    looks: &[FieldLook],
    type_of: impl Fn(&str) -> Option<&'static TypeInfo>,
    then: impl FnOnce(Field) -> R,
) -> R {
    let look = looks.iter().find(|look| look.name == name);
    let label = look.map_or_else(|| label(name), |look| tr(look.label).to_owned());
    then(Field {
        label: &label,
        info: type_of(name),
        default: owner.default.and_then(|default| default.get(name)),
        look,
        mixed: part(owner.mixed, name),
        fold: owner.fold.with(name),
        ..owner
    })
}

/// The title of a structure or of a list.
///
/// # Arguments
///
/// * `label` - What the user reads.
/// * `field` - The structure or the list.
/// * `summary` - Of its values, if it starts closed.
pub(super) fn fold<'a>(label: &'a str, field: Field, summary: Option<&'a str>) -> Fold<'a> {
    let title = Fold::new(field.fold, label).indent(field.indent);
    match summary {
        Some(summary) => title.closed(summary),
        None => title,
    }
}

/// The summary of a structure or of a list, if it starts closed.
///
/// # Arguments
///
/// * `value` - The structure or the list.
/// * `field` - What is known about it.
pub(super) fn closed_summary(value: &Value, field: Field) -> Option<String> {
    let is_closed = field.look.is_some_and(|look| look.is_closed);
    is_closed.then(|| summary(value, field).unwrap_or_default())
}

/// `field_of_view` becomes "Field of view".
///
/// # Arguments
///
/// * `name` - The name of the field in the code.
fn label(name: &str) -> String {
    let text = name.replace('_', " ");
    let mut letters = text.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}
