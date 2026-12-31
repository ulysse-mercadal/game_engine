//! Controls for the value of any type.

mod field;
mod list;
mod structure;
mod types;
mod variants;

pub use field::{Field, differences};
pub use structure::named_field;
pub use types::{field_type, file_kind, is_color, is_handle, is_layer, is_list, item_type, path};

use field::part;
use list::{edit_items, edit_list};
use structure::{closed_summary, edit_fields, fold};
use types::{is_scale, is_vector};
use variants::{edit_enum, edit_option};

use crate::file::file_choices;
use crate::first_value::is_option;
use crate::list_change::ListChange;
use crate::numbers::{self, Angle};
use crate::objects::ObjectChoices;
use asset_editor_types::{FileChoices, file_field};
use bevy_reflect::TypeInfo;
use editor_api::egui::{Id, RichText, Ui};
use editor_api::ui_kit::{
    Property, Theme, check_row, choice, link_toggle, next_line, size, text, tr,
};
use editor_api::{ComponentLook, PanelContext, WorldView};
use engine_api::ecs::Value;
use scene_editor_types::{ToolSettings, layer_label, layer_names};
use std::cell::Cell;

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
    /// It is an option that some objects did not have. The others keep what they have.
    Filled,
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
        let files = file_choices(ui, ctx, look, value);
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
