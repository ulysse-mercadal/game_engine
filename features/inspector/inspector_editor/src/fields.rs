//! Controls for the value of any type.

use crate::file::{FileChoices, file_field};
use crate::first_value::{first_item, first_value, first_variant, is_option};
use crate::list_change::ListChange;
use crate::numbers::{self, Angle};
use crate::objects::ObjectChoices;
use bevy_reflect::enums::{EnumInfo, VariantInfo};
use bevy_reflect::{NamedField, TypeInfo, UnnamedField};
use editor_api::egui::{Id, RichText, Ui};
use editor_api::ui_kit::{
    ItemAction, ListAction, ListItems, Property, Theme, check_box, check_row, choice, link_toggle,
    list_buttons, next_line, section, size, text, tr,
};
use editor_api::{ComponentLook, FieldKind, FieldLook, PanelContext, WorldView};
use engine_api::ecs::Value;
use scene_editor_types::{ToolSettings, layer_label, layer_names};
use serde_json::Map;
use serde_json::value::Index;
use std::cell::Cell;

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
    pub change: Change,
}

/// What happened to the part that changed.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Change {
    /// It is another value.
    #[default]
    Value,
    /// It is a rotation, and only this changed.
    Angle(Angle),
    /// It is a list, and only this changed.
    List(ListChange),
}

/// What the user chose for every value.
pub struct Options<'a> {
    /// What angles are multiples of, in degrees.
    pub angle_step: Option<f64>,
    /// Whether the axes of a scale keep their proportions. The user can change it.
    pub links_scale: Cell<bool>,
    /// Names of the layers that can be chosen.
    pub layers: Vec<String>,
    pub files: FileChoices,
    pub objects: ObjectChoices<'a>,
    /// For each field that has some.
    pub choices: Vec<FieldChoices>,
}

impl<'a> Options<'a> {
    /// What the fields of a value need.
    pub fn read(
        ui: &Ui,
        ctx: &mut PanelContext<'a>,
        look: Option<&ComponentLook>,
        value: &Value,
    ) -> Self {
        let files = FileChoices::read(ui, ctx, look, value);
        let settings = ctx.session.get_or_default::<ToolSettings>();
        Self {
            angle_step: settings.steps().map(|steps| f64::from(steps.angle)),
            links_scale: Cell::new(settings.links_scale),
            layers: layer_names(ctx.world),
            objects: ObjectChoices::new(ctx.world),
            files,
            choices: FieldChoices::read(ctx.world, look),
        }
    }
}

/// What the user can choose in the fields with this name and this label.
pub struct FieldChoices {
    pub name: &'static str,
    pub label: &'static str,
    /// The value, and what the user reads.
    pub all: Vec<(String, String)>,
}

impl FieldChoices {
    /// What the texts of a component can be, even those inside of a structure.
    ///
    /// # Arguments
    ///
    /// * `world` - where to look
    /// * `look` - the one of the component
    pub fn read(world: WorldView, look: Option<&ComponentLook>) -> Vec<Self> {
        let mut found = Vec::new();
        let mut waiting: Vec<_> = look.into_iter().flat_map(|look| &look.fields).collect();
        while let Some(field) = waiting.pop() {
            waiting.extend(&field.fields);
            if let Some(choices) = field.choices {
                found.push(Self {
                    name: field.name,
                    label: field.label,
                    all: choices(world),
                });
            }
        }
        found
    }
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
    options: &'a Options<'a>,
}

/// Shows the value of a component, whose type may be unknown, and lets the user change
/// it. `mixed` comes from [`differences`].
pub fn edit(
    ui: &mut Ui,
    value: &mut Value,
    info: Option<&'static TypeInfo>,
    default: Option<&Value>,
    look: Option<&ComponentLook>,
    mixed: &Value,
    options: &Options,
) -> Option<Edit> {
    let field = Field {
        label: tr("Value"),
        info,
        default,
        look: None,
        mixed,
        indent: 0.0,
        options,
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
        Some(TypeInfo::Enum(info)) if is_option(info.type_path_table().module_path()) => {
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
            let looks = field.look.map_or(&[][..], |look| &look.fields);
            let content = |ui: &mut Ui| edit_fields(ui, fields, field.inside(), looks);
            group(ui, field.label, field.indent, content)
        }
        Value::Array(items) if is_list(field.info) => edit_list(ui, items, field),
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
    let place = next_line(ui, size::FIELD);
    let mut line = Property::new(field.label)
        .changed(field.is_changed(value))
        .indent(field.indent);
    if value.is_array() && !is_color(field) {
        line = line.needs_room();
    }
    let (edit, is_reset) = line.show(ui, |ui| control(ui, value));
    if is_scale(field) {
        let links = &field.options.links_scale;
        if link_toggle(ui, place, tr("Keep the proportions"), links.get()) {
            links.set(!links.get());
        }
    }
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
        Value::String(layer) if is_layer(field) => edit_layer(ui, layer, field),
        Value::String(chosen) if choices(field).is_some() => edit_choice(ui, chosen, field),
        Value::String(path) if file_kind(field).is_some() => {
            let shown = (!is_mixed).then_some(&**path);
            let kind = file_kind(field).unwrap_or_default();
            *path = file_field(ui, label, shown, kind, &field.options.files)?;
            Some(Edit::default())
        }
        Value::String(written) if !is_handle(info) => {
            let shown = (!is_mixed).then_some(&**written);
            *written = text(ui, label, shown, |_| None)?;
            Some(Edit::default())
        }
        // Only the text of an entity is left.
        Value::String(_) => edit_object(ui, value, field, false),
        Value::Array(items) if path(info) == "glam::Quat" => {
            numbers::edit_rotation(ui, label, items, is_mixed, field.options.angle_step)
        }
        Value::Array(items) if is_color(field) => numbers::edit_color(ui, label, items, is_mixed),
        Value::Array(items) => {
            let kind = path(item_type(info, 0));
            let is_mixed = |index: usize| !part(field.mixed, index).is_null();
            numbers::edit_vector(ui, label, items, is_mixed, kind, field.look)
        }
        Value::Null | Value::Object(_) => note(ui, tr("No value")),
    }
}

fn edit_object(ui: &mut Ui, value: &mut Value, field: Field, optional: bool) -> Option<Edit> {
    let shown = (!field.is_mixed()).then_some(&*value);
    let objects = &field.options.objects;
    *value = objects.field(ui, field.label, shown, optional)?;
    Some(Edit::default())
}

/// Chooses among the layers that objects are in.
fn edit_layer(ui: &mut Ui, layer: &mut String, field: Field) -> Option<Edit> {
    let names = &field.options.layers;
    let labels: Vec<_> = names.iter().map(|name| layer_label(name)).collect();
    let shown = (!field.is_mixed()).then(|| layer_label(layer));
    let chosen = choice(ui, field.label, shown, &labels)?;
    layer.clone_from(&names[chosen]);
    Some(Edit::default())
}

/// Chooses among what a plugin allows. The current value may not exist anymore.
fn edit_choice(ui: &mut Ui, chosen: &mut String, field: Field) -> Option<Edit> {
    let all = choices(field)?;
    let labels: Vec<_> = all.iter().map(|(_, label)| label.as_str()).collect();
    let known = all.iter().find(|(value, _)| value == chosen);
    let current = match known {
        Some((_, label)) => label.as_str(),
        None if chosen.is_empty() => field.absent(tr("None")),
        None => chosen.as_str(),
    };
    let current = (!field.is_mixed()).then_some(current);
    let index = choice(ui, field.label, current, &labels)?;
    chosen.clone_from(&all[index].0);
    Some(Edit::default())
}

fn choices<'a>(field: Field<'a>) -> Option<&'a [(String, String)]> {
    let look = field.look.filter(|look| look.choices.is_some())?;
    let mut all = field.options.choices.iter();
    let found = all.find(|it| it.name == look.name && it.label == look.label)?;
    Some(&found.all)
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

    /// Whether it is another value than the one of a new component.
    fn is_changed(self, value: &Value) -> bool {
        self.default
            .is_some_and(|default| self.is_mixed() || default != value)
    }

    /// What to show when there is no value.
    fn absent(self, usual: &'static str) -> &'static str {
        let own = self.look.map(|look| tr(look.absent));
        own.filter(|text| !text.is_empty()).unwrap_or(usual)
    }

    /// An item of a list.
    fn item(self, index: usize, label: &'a str) -> Self {
        Self {
            label,
            info: item_type(self.info, index),
            default: self.default.and_then(|default| default.get(index)),
            mixed: part(self.mixed, index),
            ..self
        }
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

/// Of the file that a field refers to.
fn file_kind(field: Field) -> Option<&'static str> {
    match field.look?.kind {
        FieldKind::File(kind) => Some(kind),
        _ => None,
    }
}

fn is_layer(field: Field) -> bool {
    field.look.is_some_and(|look| look.kind == FieldKind::Layer)
}

fn is_scale(field: Field) -> bool {
    field.look.is_some_and(|look| look.kind == FieldKind::Scale)
}

/// Whether the user can add and remove items.
fn is_list(info: Option<&TypeInfo>) -> bool {
    matches!(info, Some(TypeInfo::List(_)))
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
        let label = look.map_or_else(|| label(name), |look| tr(look.label).to_owned());
        let field = Field {
            label: &label,
            info: type_of(name),
            default: owner.default.and_then(|default| default.get(name)),
            look,
            mixed: part(owner.mixed, name),
            indent: owner.indent,
            options: owner.options,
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

/// A list whose items can be added, removed and moved.
fn edit_list(ui: &mut Ui, items: &mut Vec<Value>, field: Field) -> Option<Edit> {
    let title = next_line(ui, size::ROW);
    let label = format!("{} ({})", field.label, items.len());
    let content = |ui: &mut Ui| edit_list_items(ui, items, field);
    let edit = group(ui, &label, field.indent, content);
    let first = item_type(field.info, 0).and_then(|info| first_item(info, field.look));
    let first = first.filter(|_| items.len() < MAX_ITEMS);
    let default = field.default.and_then(Value::as_array);
    let is_changed = default.is_some_and(|default| field.is_mixed() || default != items);
    match list_buttons(ui, title, field.label, first.is_some(), is_changed) {
        Some(ListAction::Add) => Some(change_list(items, ListChange::Add(first?))),
        Some(ListAction::Reset) => {
            items.clone_from(default?);
            Some(Edit::default())
        }
        None => edit,
    }
}

fn edit_list_items(ui: &mut Ui, items: &mut Vec<Value>, list: Field) -> Option<Edit> {
    if items.is_empty() {
        return list_note(ui, list, list.absent(tr("Empty list")));
    }
    if items.len() > MAX_ITEMS {
        return list_note(ui, list, tr("Too many items to show them"));
    }
    // Items have no value of their own to go back to: they move.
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
fn list_note(ui: &mut Ui, list: Field, text: &str) -> Option<Edit> {
    let line = Property::new("").indent(list.inside().indent);
    line.show(ui, |ui| note(ui, text)).0
}

fn change_list(items: &mut Vec<Value>, change: ListChange) -> Edit {
    change.apply(items);
    Edit {
        change: Change::List(change),
        ..Edit::default()
    }
}

/// Height of the line that a value starts with: the title of a group or a field.
fn first_line(value: &Value, info: Option<&TypeInfo>) -> f32 {
    match info {
        Some(TypeInfo::Enum(_)) => size::FIELD,
        _ if is_group(value, info) => size::ROW,
        _ => size::FIELD,
    }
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
            let shown = (field.mixed != &Value::Bool(true)).then_some(is_some);
            check_box(ui, field.label, shown)
        });
        if toggle.inner {
            *value = first.filter(|_| !is_some).unwrap_or(Value::Null);
            return Some(Edit::default());
        }
        // An enum has a line of its own, with the list of its variants.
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
fn is_group(value: &Value, info: Option<&TypeInfo>) -> bool {
    match value {
        Value::Object(_) => true,
        Value::Array(items) => is_list(info) || !is_vector(items),
        _ => false,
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
