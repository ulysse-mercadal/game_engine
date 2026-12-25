//! Controls for the value of any type.

use crate::file::{FileChoices, file_field};
use crate::first_value::{first_item, first_value, first_variant, is_option};
use crate::list_change::ListChange;
use crate::numbers::{self, Angle};
use crate::objects::ObjectChoices;
use crate::summary::summary;
use bevy_reflect::enums::{EnumInfo, VariantInfo};
use bevy_reflect::{NamedField, TypeInfo, UnnamedField};
use editor_api::egui::{Id, RichText, Ui};
use editor_api::ui_kit::{
    Fold, ItemAction, ListAction, ListItems, Property, SEPARATOR, Theme, axis_toggles, check_box,
    check_row, choice, link_toggle, list_buttons, next_line, size, text, tr, unfold,
};
use editor_api::{
    ComponentLook, FieldGroup, FieldKind, FieldLook, GroupKind, PanelContext, WorldView,
};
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
    /// It is a structure, and only the fields with these names changed.
    Fields(Vec<String>),
}

/// What the user chose for every value.
pub struct Options<'a> {
    /// Where it is remembered which groups are open.
    pub folds: Id,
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
    ///
    /// # Arguments
    ///
    /// * `ui` - Where they are drawn.
    /// * `ctx` - What the editor gives to the panel.
    /// * `folds` - Where it is remembered which groups are open. The same for the component of
    ///   every object, so that what is closed stays so.
    /// * `look` - The one of the component.
    /// * `value` - The component.
    pub fn read(
        ui: &Ui,
        ctx: &mut PanelContext<'a>,
        folds: Id,
        look: Option<&ComponentLook>,
        value: &Value,
    ) -> Self {
        let files = FileChoices::read(ui, ctx, look, value);
        let settings = ctx.session.get_or_default::<ToolSettings>();
        Self {
            folds,
            angle_step: settings.steps().map(|steps| f64::from(steps.angle)),
            links_scale: Cell::new(settings.links_scale),
            layers: layer_names(ctx.world),
            objects: ObjectChoices::new(ctx.world),
            files,
            choices: FieldChoices::read(ctx.world, look, value),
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
    /// * `world` - Where to look.
    /// * `look` - The one of the component.
    /// * `value` - The component, for the choices that depend on it.
    pub fn read(world: WorldView, look: Option<&ComponentLook>, value: &Value) -> Vec<Self> {
        let mut found = Vec::new();
        let mut waiting: Vec<_> = look.into_iter().flat_map(|look| &look.fields).collect();
        while let Some(field) = waiting.pop() {
            waiting.extend(&field.fields);
            if let Some(choices) = field.choices {
                found.push(Self {
                    name: field.name,
                    label: field.label,
                    all: choices(world, value),
                });
            }
        }
        found
    }
}

impl Edit {
    /// The same, for the value that holds this one under a name or an index.
    ///
    /// # Arguments
    ///
    /// * `name` - The name or the index.
    pub fn inside(mut self, name: &str) -> Self {
        let name = name.replace('~', "~0").replace('/', "~1");
        self.path = format!("/{name}{}", self.path);
        self
    }
}

/// What is known about a value, apart from the value.
#[derive(Clone, Copy)]
pub struct Field<'a> {
    pub label: &'a str,
    pub info: Option<&'static TypeInfo>,
    /// The one of a new component.
    default: Option<&'a Value>,
    pub look: Option<&'a FieldLook>,
    /// What differs between the values that this one stands for, see [`differences`].
    mixed: &'a Value,
    /// Where it is remembered whether it is open.
    fold: Id,
    indent: f32,
    options: &'a Options<'a>,
}

/// Shows the value of a component, whose type may be unknown, and lets the user change
/// it. Returns what they changed.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `value` - The value, as it is saved.
/// * `info` - Its type. `None` if it is unknown.
/// * `default` - The one of a new component.
/// * `look` - How to show the component.
/// * `mixed` - What differs with the other entities, from [`differences`].
/// * `options` - What the fields need from the editor.
pub fn edit(
    ui: &mut Ui,
    value: &mut Value,
    info: Option<&'static TypeInfo>,
    default: Option<&Value>,
    look: Option<&ComponentLook>,
    mixed: &Value,
    options: &Options,
) -> Option<Edit> {
    let field = Field::whole(info, default, mixed, options);
    let looks = look.map_or(&[][..], |look| &look.fields);
    match (value, info) {
        (Value::Object(fields), None | Some(TypeInfo::Struct(_))) => {
            let groups = look.map_or(&[][..], |look| &look.groups);
            edit_fields(ui, fields, field, looks, groups)
        }
        (value, _) => edit_field(ui, value, field),
    }
}

/// A line for the value, and more below for what it holds.
///
/// A type around a single value is saved like the value, so it is shown like it.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `value` - The value.
/// * `field` - What is known about the value.
fn edit_field(ui: &mut Ui, value: &mut Value, field: Field) -> Option<Edit> {
    match field.info {
        Some(TypeInfo::Enum(info)) if is_option(info.type_path_table().module_path()) => {
            return edit_option(ui, value, field, info);
        }
        Some(TypeInfo::Enum(info)) => return edit_enum(ui, value, field, info),
        Some(TypeInfo::TupleStruct(wrapper)) if wrapper.field_len() == 1 => {
            let info = item_type(field.info, 0);
            return edit_field(ui, value, Field { info, ..field });
        }
        _ => {}
    }
    let summary = closed_summary(value, field);
    match value {
        Value::Object(fields) => {
            let looks = field.look.map_or(&[][..], |look| &look.fields);
            let content = |ui: &mut Ui| edit_fields(ui, fields, field.inside(), looks, &[]);
            fold(field.label, field, summary.as_deref())
                .show(ui, content)
                .flatten()
        }
        Value::Array(items) if is_list(field.info) => {
            edit_list(ui, items, field, summary.as_deref())
        }
        Value::Array(items) if !is_vector(items) => {
            let label = format!("{} ({})", field.label, items.len());
            let content = |ui: &mut Ui| edit_items(ui, items, field.inside());
            fold(&label, field, None).show(ui, content).flatten()
        }
        _ => edit_line(ui, value, field, |ui, value| control(ui, value, field)),
    }
}

/// The name of a value, a control, and the arrow that resets it.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `value` - The value.
/// * `field` - What is known about the value.
/// * `control` - Draws the control. Returns what the user changed.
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

/// The control for a value that fits in a line. Returns what the user changed.
///
/// A text is a layer, a choice, a file or what the user writes, depending on its field. Any
/// other one is an entity.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `value` - The value.
/// * `field` - What is known about the value.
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

/// A list to choose an object.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `value` - The object, as it is saved.
/// * `field` - What is known about the value.
/// * `optional` - Whether the user can choose none.
fn edit_object(ui: &mut Ui, value: &mut Value, field: Field, optional: bool) -> Option<Edit> {
    let shown = (!field.is_mixed()).then_some(&*value);
    let objects = &field.options.objects;
    *value = objects.field(ui, field.label, shown, optional)?;
    Some(Edit::default())
}

/// Chooses among the layers that objects are in.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `layer` - The name of the layer.
/// * `field` - What is known about the value.
fn edit_layer(ui: &mut Ui, layer: &mut String, field: Field) -> Option<Edit> {
    let names = &field.options.layers;
    let labels: Vec<_> = names.iter().map(|name| layer_label(name)).collect();
    let shown = (!field.is_mixed()).then(|| layer_label(layer));
    let chosen = choice(ui, field.label, shown, &labels)?;
    layer.clone_from(&names[chosen]);
    Some(Edit::default())
}

/// Chooses among what a plugin allows. The current value may not exist anymore.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `chosen` - The value, among what the plugin allows.
/// * `field` - What is known about the value.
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

/// What the user can choose for a text, if a plugin gave a list: the values and their names.
///
/// # Arguments
///
/// * `field` - What is known about the text.
pub fn choices<'a>(field: Field<'a>) -> Option<&'a [(String, String)]> {
    let look = field.look.filter(|look| look.choices.is_some())?;
    let mut all = field.options.choices.iter();
    let found = all.find(|it| it.name == look.name && it.label == look.label)?;
    Some(&found.all)
}

/// Some text in place of a control. Never changes anything.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `text` - What to write, in the language of the user.
fn note(ui: &mut Ui, text: &str) -> Option<Edit> {
    let color = Theme::of(ui).muted;
    ui.label(RichText::new(text).color(color));
    None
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
fn part(mixed: &Value, index: impl Index) -> &Value {
    match mixed {
        Value::Bool(_) => mixed,
        _ => mixed.get(index).unwrap_or(&Value::Null),
    }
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
    fn is_changed(self, value: &Value) -> bool {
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
    fn absent(self, usual: &'static str) -> &'static str {
        let own = self.look.map(|look| tr(look.absent));
        own.filter(|text| !text.is_empty()).unwrap_or(usual)
    }

    /// An item of a list.
    ///
    /// # Arguments
    ///
    /// * `index` - Its place in the list.
    /// * `label` - Its name for the user.
    fn item(self, index: usize, label: &'a str) -> Self {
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
    fn inside(self) -> Self {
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
    fn content(self, info: Option<&'static TypeInfo>, default: Option<&'a Value>) -> Self {
        Self {
            info,
            default,
            ..self
        }
    }
}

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
fn is_scale(field: Field) -> bool {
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
fn is_vector(items: &[Value]) -> bool {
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

/// Shows fields in the order of the code, then the others.
///
/// # Arguments
///
/// * `ui` - Where they are drawn.
/// * `fields` - The values, by name.
/// * `owner` - What is known about the structure.
/// * `looks` - Those of its fields.
/// * `groups` - The fields that show together.
fn edit_fields(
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
    let parts = named_parts(fields, names, groups);
    edit_named(ui, parts, owner, looks, type_of)
}

/// A field, or several of them together.
enum Part<'a> {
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
fn named_parts<'a>(
    fields: &'a mut Map<String, Value>,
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
fn edit_named(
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
fn fold<'a>(label: &'a str, field: Field, summary: Option<&'a str>) -> Fold<'a> {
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
fn closed_summary(value: &Value, field: Field) -> Option<String> {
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

/// A field for each item of an array, whose length does not change.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `items` - The items.
/// * `owner` - What is known about the array.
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
///
/// # Arguments
///
/// * `ui` - Where it is drawn.
/// * `items` - The list.
/// * `field` - What is known about it.
/// * `summary` - What it says while it is closed. `None` if it starts open.
fn edit_list(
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
    let first = item_type(field.info, 0).and_then(|info| first_item(info, field.look));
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

/// An option is saved as its content, or as nothing. A box tells whether there is
/// something.
///
/// An enum inside an option has a line of its own below, with the list of its variants.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `value` - The option.
/// * `field` - What is known about the value.
/// * `info` - The type of the option.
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
fn is_group(value: &Value, info: Option<&TypeInfo>) -> bool {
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
