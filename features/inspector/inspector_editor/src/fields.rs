//! Controls for the value of any type.

use crate::numbers::{self, Angle};
use bevy_reflect::enums::{EnumInfo, VariantInfo};
use bevy_reflect::{NamedField, TypeInfo, UnnamedField};
use editor_api::egui::{Id, RichText, Ui};
use editor_api::ui_kit::{Property, Theme, check_box, check_row, choice, section, size, text};
use editor_api::{ComponentLook, FieldKind, FieldLook};
use engine_api::ecs::Value;
use serde_json::Map;
use serde_json::value::Index;

/// Longer lists would be slow to draw at each frame.
const MAX_ITEMS: usize = 100;
/// Numbers next to each other, when there are no more than this.
const MAX_VECTOR: usize = 4;

/// How a value was changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Edit {
    /// The widget on which the mouse is held, when more changes are likely to follow.
    pub gesture: Option<Id>,
    /// Where the part that changed is in the value, see [`Value::pointer`].
    pub path: String,
    /// The part is a rotation, and only this changed.
    pub angle: Option<Angle>,
}

impl Edit {
    /// The same, for the value that holds this one under a name or an index.
    pub fn inside(mut self, name: &str) -> Self {
        let name = name.replace('~', "~0").replace('/', "~1");
        self.path = format!("/{name}{}", self.path);
        self
    }
}

/// What is known about a value, apart from the value.
#[derive(Clone, Copy)]
struct Field<'a> {
    label: &'a str,
    info: Option<&'static TypeInfo>,
    /// The one of a new component.
    default: Option<&'a Value>,
    look: Option<&'a FieldLook>,
    /// What differs between the values that this one stands for, see [`differences`].
    mixed: &'a Value,
    indent: f32,
    /// What angles are multiples of, in degrees.
    angle_step: Option<f64>,
}

/// Shows the value of a component, whose type may be unknown, and lets the user change
/// it. `mixed` comes from [`differences`]. Rotations go by `angle_step` degrees, if any.
pub fn edit(
    ui: &mut Ui,
    value: &mut Value,
    info: Option<&'static TypeInfo>,
    default: Option<&Value>,
    look: Option<&ComponentLook>,
    mixed: &Value,
    angle_step: Option<f64>,
) -> Option<Edit> {
    let field = Field {
        label: "Valeur",
        info,
        default,
        look: None,
        mixed,
        indent: 0.0,
        angle_step,
    };
    let looks = look.map_or(&[][..], |look| &look.fields);
    match (value, info) {
        (Value::Object(fields), None | Some(TypeInfo::Struct(_))) => {
            edit_fields(ui, fields, field, looks)
        }
        (value, _) => edit_field(ui, value, field),
    }
}

/// A line for the value, and more below for what it holds.
fn edit_field(ui: &mut Ui, value: &mut Value, field: Field) -> Option<Edit> {
    match field.info {
        Some(TypeInfo::Enum(info)) if is_option(info) => {
            return edit_option(ui, value, field, info);
        }
        Some(TypeInfo::Enum(info)) => return edit_enum(ui, value, field, info),
        // A type around a single value is saved like the value.
        Some(TypeInfo::TupleStruct(wrapper)) if wrapper.field_len() == 1 => {
            let info = item_type(field.info, 0);
            return edit_field(ui, value, Field { info, ..field });
        }
        _ => {}
    }
    match value {
        Value::Object(fields) => {
            let content = |ui: &mut Ui| edit_fields(ui, fields, field.inside(), &[]);
            group(ui, field.label, field.indent, content)
        }
        Value::Array(items) if !is_vector(items) => {
            let label = format!("{} ({})", field.label, items.len());
            let content = |ui: &mut Ui| edit_items(ui, items, field.inside());
            group(ui, &label, field.indent, content)
        }
        _ => edit_line(ui, value, field, |ui, value| control(ui, value, field)),
    }
}

/// The name of a value, a control, and the arrow that resets it.
fn edit_line(
    ui: &mut Ui,
    value: &mut Value,
    field: Field,
    control: impl FnOnce(&mut Ui, &mut Value) -> Option<Edit>,
) -> Option<Edit> {
    let is_changed = field
        .default
        .is_some_and(|default| field.is_mixed() || default != value);
    let mut line = Property::new(field.label)
        .changed(is_changed)
        .indent(field.indent);
    if value.is_array() && !is_color(field) {
        line = line.needs_room();
    }
    let (edit, is_reset) = line.show(ui, |ui| control(ui, value));
    match field.default.filter(|_| is_reset) {
        Some(default) => {
            *value = default.clone();
            Some(Edit::default())
        }
        None => edit,
    }
}

fn control(ui: &mut Ui, value: &mut Value, field: Field) -> Option<Edit> {
    let Field { label, info, .. } = field;
    let is_mixed = field.is_mixed();
    match value {
        Value::Bool(is_checked) => {
            let shown = (!is_mixed).then_some(*is_checked);
            let is_clicked = check_row(ui, label, shown);
            if is_clicked {
                *is_checked = is_mixed || !*is_checked;
            }
            is_clicked.then(Edit::default)
        }
        Value::Number(number) => numbers::edit(ui, label, number, is_mixed, path(info), field.look),
        Value::String(written) if !is_handle(info) => {
            let shown = (!is_mixed).then_some(&**written);
            *written = text(ui, label, shown, |_| None)?;
            Some(Edit::default())
        }
        Value::Array(items) if path(info) == "glam::Quat" => {
            numbers::edit_rotation(ui, label, items, is_mixed, field.angle_step)
        }
        Value::Array(items) if is_color(field) => numbers::edit_color(ui, label, items, is_mixed),
        Value::Array(items) => {
            let kind = path(item_type(info, 0));
            let is_mixed = |index: usize| !part(field.mixed, index).is_null();
            numbers::edit_vector(ui, label, items, is_mixed, kind, field.look)
        }
        // The text of an entity means nothing to edit by hand.
        Value::String(text) => note(ui, text),
        Value::Null | Value::Object(_) => note(ui, "Aucune valeur"),
    }
}

fn note(ui: &mut Ui, text: &str) -> Option<Edit> {
    let color = Theme::of(ui).muted;
    ui.label(RichText::new(text).color(color));
    None
}

fn group(
    ui: &mut Ui,
    label: &str,
    indent: f32,
    content: impl FnOnce(&mut Ui) -> Option<Edit>,
) -> Option<Edit> {
    let id = ui.scope_id().with("group");
    section(ui, id, label, indent, content).flatten()
}

/// Of a value with others, as a value of the same shape: nothing where they are all the
/// same, `true` where one of them is another value.
pub fn differences(value: &Value, others: &[Value]) -> Value {
    difference(value, &others.iter().collect::<Vec<_>>())
}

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
fn part(mixed: &Value, index: impl Index) -> &Value {
    match mixed {
        Value::Bool(_) => mixed,
        _ => mixed.get(index).unwrap_or(&Value::Null),
    }
}

impl<'a> Field<'a> {
    fn is_mixed(self) -> bool {
        !self.mixed.is_null()
    }

    /// What its content starts from.
    fn inside(self) -> Self {
        Self {
            look: None,
            indent: self.indent + size::INDENT,
            ..self
        }
    }

    /// The same place, for the content of an option or of a variant.
    fn content(self, info: Option<&'static TypeInfo>, default: Option<&'a Value>) -> Self {
        Self {
            info,
            default,
            ..self
        }
    }
}

fn path(info: Option<&TypeInfo>) -> &str {
    info.map_or("", |info| info.type_path())
}

fn is_handle(info: Option<&TypeInfo>) -> bool {
    path(info).ends_with("::Entity")
}

fn is_color(field: Field) -> bool {
    field.look.is_some_and(|look| look.kind == FieldKind::Color)
}

/// Whether the items fit in a single field.
fn is_vector(items: &[Value]) -> bool {
    !items.is_empty() && items.len() <= MAX_VECTOR && items.iter().all(Value::is_number)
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

/// Shows fields in the order of the code, then the others.
fn edit_fields(
    ui: &mut Ui,
    fields: &mut Map<String, Value>,
    owner: Field,
    looks: &[FieldLook],
) -> Option<Edit> {
    let names = match owner.info {
        Some(TypeInfo::Struct(info)) => info.field_names(),
        _ => &[],
    };
    let type_of = |name: &str| field_type(owner.info, name);
    edit_named(ui, fields, owner, names, looks, type_of)
}

fn edit_named(
    ui: &mut Ui,
    fields: &mut Map<String, Value>,
    owner: Field,
    names: &[&str],
    looks: &[FieldLook],
    type_of: impl Fn(&str) -> Option<&'static TypeInfo>,
) -> Option<Edit> {
    let mut fields: Vec<_> = fields.iter_mut().collect();
    let position = |name: &str| names.iter().position(|known| *known == name);
    fields.sort_by_key(|(name, _)| position(name).unwrap_or(names.len()));
    let mut result = None;
    for (name, value) in fields {
        let look = looks.iter().find(|look| look.name == name);
        let label = look.map_or_else(|| label(name), |look| look.label.to_owned());
        let field = Field {
            label: &label,
            info: type_of(name),
            default: owner.default.and_then(|default| default.get(name)),
            look,
            mixed: part(owner.mixed, name),
            indent: owner.indent,
            angle_step: owner.angle_step,
        };
        let edit = ui.push_id(name, |ui| edit_field(ui, value, field));
        result = result.or(edit.inner.map(|edit| edit.inside(name)));
    }
    result
}

/// `field_of_view` becomes "Field of view".
fn label(name: &str) -> String {
    let text = name.replace('_', " ");
    let mut letters = text.chars();
    let first = letters.next().map(char::to_uppercase);
    first.into_iter().flatten().chain(letters).collect()
}

fn edit_items(ui: &mut Ui, items: &mut [Value], owner: Field) -> Option<Edit> {
    if items.is_empty() {
        return note(ui, "Liste vide");
    }
    if items.len() > MAX_ITEMS {
        return note(ui, "Trop d'éléments pour les afficher");
    }
    let mut result = None;
    for (index, item) in items.iter_mut().enumerate() {
        let label = index.to_string();
        let field = Field {
            label: &label,
            info: item_type(owner.info, index),
            default: owner.default.and_then(|default| default.get(index)),
            mixed: part(owner.mixed, index),
            ..owner
        };
        let edit = ui.push_id(index, |ui| edit_field(ui, item, field));
        result = result.or(edit.inner.map(|edit| edit.inside(&label)));
    }
    result
}

fn is_option(info: &EnumInfo) -> bool {
    info.type_path_table().module_path() == Some("core::option")
}

/// An option is saved as its content, or as nothing. A box tells whether there is
/// something.
fn edit_option(
    ui: &mut Ui,
    value: &mut Value,
    field: Field,
    info: &'static EnumInfo,
) -> Option<Edit> {
    let info = match info.variant("Some") {
        Some(VariantInfo::Tuple(some)) => some.field_at(0).and_then(UnnamedField::type_info),
        _ => None,
    };
    let first = info.and_then(first_value);
    let default = field.default.filter(|default| !default.is_null());
    let content = field.content(info, default);
    let is_simple = !is_group(value);
    let edit = edit_line(ui, value, field, |ui, value| {
        let is_some = !value.is_null();
        let can_change = is_some || first.is_some();
        let toggle = ui.add_enabled_ui(can_change, |ui| {
            let shown = (field.mixed != &Value::Bool(true)).then_some(is_some);
            check_box(ui, field.label, shown)
        });
        if toggle.inner {
            *value = first.filter(|_| !is_some).unwrap_or(Value::Null);
            return Some(Edit::default());
        }
        match (is_some, is_simple) {
            (true, true) => control(ui, value, content),
            (true, false) => None,
            (false, _) => note(ui, "Aucun"),
        }
    });
    if value.is_null() || is_simple {
        return edit;
    }
    edit.or_else(|| {
        let content = Field {
            label: "Contenu",
            ..content.inside()
        };
        ui.push_id("content", |ui| edit_field(ui, value, content))
            .inner
    })
}

/// Whether a value takes more than a line.
fn is_group(value: &Value) -> bool {
    match value {
        Value::Object(_) => true,
        Value::Array(items) => !is_vector(items),
        _ => false,
    }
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
fn edit_enum(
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
    // The content of the others would have to be made up.
    let simple = info.iter().filter(|it| matches!(it, VariantInfo::Unit(_)));
    let names: Vec<_> = simple.map(VariantInfo::name).collect();
    let edit = edit_line(ui, value, field, |ui, value| {
        let shown = (field.mixed != &Value::Bool(true)).then_some(&*current);
        let chosen = choice(ui, field.label, shown, &names)?;
        *value = Value::String(names[chosen].to_owned());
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

fn edit_variant(
    ui: &mut Ui,
    content: &mut Value,
    field: Field,
    variant: &'static VariantInfo,
) -> Option<Edit> {
    match (variant, content) {
        (VariantInfo::Struct(info), Value::Object(fields)) => {
            let type_of = |name: &str| info.field(name).and_then(NamedField::type_info);
            edit_named(ui, fields, field, info.field_names(), &[], type_of)
        }
        (VariantInfo::Tuple(info), content) if info.field_len() == 1 => {
            let info = info.field_at(0)?.type_info();
            edit_field(
                ui,
                content,
                Field {
                    label: "Contenu",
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
                    label: &label,
                    info: info.field_at(index).and_then(UnnamedField::type_info),
                    default: field.default.and_then(|default| default.get(index)),
                    mixed: part(field.mixed, index),
                    ..field
                };
                let edit = ui.push_id(index, |ui| edit_field(ui, item, item_field));
                result = result.or(edit.inner.map(|edit| edit.inside(&label)));
            }
            result
        }
        _ => None,
    }
}
