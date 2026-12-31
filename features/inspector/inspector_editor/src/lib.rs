//! Shows the components of the selected entities. The fields come from their types, so
//! that every component can be edited, even without a panel of its own.

mod clipboard;
mod fields;
mod file;
mod first_value;
mod layer;
mod list_change;
mod numbers;
mod objects;
mod proportions;
mod summary;
mod values;

use asset_editor_types::AssetKinds;
use clipboard::Copied;
use editor_api::egui::{Align, Id, Layout, Rect, RichText, ScrollArea, Sense, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{
    Button, Entry, Icon, Language, SMALL, Theme, check_box, empty_state, error_details, header,
    icon_button, menu, semibold, size, text, tr, tr_with,
};
use editor_api::{
    ActionLook, ActionSettings, ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook,
    Panel, PanelContext, Place, WorldView, export_editor_plugin,
};
use engine_api::Manifest;
use engine_api::ecs::{ComponentDescriptor, Entity, Value};
use fields::{Change, Edit, Options, differences};
use inspector_editor_types::{
    AddComponent, EnableComponents, ObjectTitle, ObjectTitles, RemoveComponents, SetComponents,
    ValueEditors,
};
use layer::layer_field;
use proportions::Proportions;
use scene_editor_types::{
    ActivateObjects, DeleteObjects, DuplicateObjects, RenameObject, ToolSettings, is_inactive,
};
use scene_types::Name;
use serde_json::Map;
use values::ValueFields;

#[derive(Default)]
struct InspectorEditor;

export_editor_plugin!(InspectorEditor);

impl EditorPlugin for InspectorEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("inspector_editor", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.texts(Language::French, include_str!("../texts/fr.json"));
        registrar.panel("inspector.entity", Place::Right, Inspector);
        registrar.extension_point::<AssetKinds>();
        registrar.provide::<ValueEditors>(Box::new(ValueFields));
        registrar.provide::<ObjectTitles>(Box::new(TitleLine));
        registrar.action(ActionLook::<SetComponents>::new("Change a component"));
        registrar.action(ActionLook::<AddComponent>::new("Add a component"));
        registrar.action(ActionLook::<RemoveComponents>::new("Remove a component"));
        registrar.action(ActionLook::<EnableComponents>::new(
            "Enable or disable a component",
        ));
    }
}

/// Comparing more objects than this at each frame would be slow.
const MAX_ENTITIES: usize = 500;
/// What the name takes of the first line, beside the layer.
const NAME_SHARE: f32 = 0.54;

struct Inspector;

impl Panel for Inspector {
    fn title(&self) -> &str {
        "Properties"
    }

    fn icon(&self) -> Icon {
        Icon::Transform
    }

    /// Each entity has its own controls: a text being written for one must not go to
    /// another.
    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let entities = ctx.selection.entities().to_vec();
        let Some(main) = ctx.selection.main() else {
            let help =
                tr("Click an object in the 3D view or in the hierarchy to change its properties.");
            empty_state(ui, Icon::Select, tr("Nothing is selected"), help);
            return;
        };
        if entities.len() > MAX_ENTITIES {
            let title = tr_with("{count} selected objects", &[("count", &entities.len())]);
            let help = tr("There are too many objects to change their properties together.");
            empty_state(ui, Icon::Group, &title, help);
            return;
        }
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.push_id(main, |ui| entities_ui(ui, ctx, &entities));
        });
    }
}

/// The first line of the panel, for the others too.
struct TitleLine;

impl ObjectTitle for TitleLine {
    fn show(&self, ui: &mut Ui, ctx: &mut PanelContext, objects: &[Entity]) {
        title(ui, ctx, objects);
    }
}

/// Shows the values of the last entity, the main one. What the user changes is changed
/// for all of them.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `entities` - The selected entities. The last one is the main one.
fn entities_ui(ui: &mut Ui, ctx: &mut PanelContext, entities: &[Entity]) {
    title(ui, ctx, entities);
    ui.add_space(8.0);
    let shared = shared_components(ctx.world, entities);
    let looks = ctx.looks;
    let components = shared.iter().filter_map(|id| ctx.world.component(id));
    let components = components.map(|component| (component, looks.get(component.id)));
    let mut components: Vec<_> = components.filter(is_visible).collect();
    components.sort_by_key(|(component, look)| {
        let is_first = look.is_some_and(|look| look.is_always_on);
        (!is_first, component.is_relation(), component.id)
    });
    for (component, look) in components {
        ui.push_id(component.id, |ui| {
            component_ui(ui, ctx, entities, component, look);
        });
        ui.add_space(6.0);
    }
    add_menu(ui, ctx, entities, &shared);
    ui.add_space(12.0);
}

/// The components that every entity has.
///
/// # Arguments
///
/// * `world` - Where the entities are.
/// * `entities` - The entities.
fn shared_components(world: WorldView, entities: &[Entity]) -> Vec<&'static str> {
    let mut entities = entities.iter().map(|entity| world.components_of(*entity));
    let mut shared = entities.next_back().unwrap_or_default();
    for present in entities {
        shared.retain(|component| present.contains(component));
    }
    shared
}

/// Whether the user can see a component.
///
/// # Arguments
///
/// * `look` - The component, with how to show it.
fn is_visible((_, look): &(&ComponentDescriptor, Option<&ComponentLook>)) -> bool {
    look.is_none_or(|look| !look.is_hidden)
}

/// Whether the entities themselves are active, rather than their parents. `None` if some
/// are and others are not.
///
/// # Arguments
///
/// * `world` - Where the entities are.
/// * `entities` - The entities.
fn activity(world: WorldView, entities: &[Entity]) -> Option<bool> {
    let active = entities.iter().filter(|it| !is_inactive(world, **it));
    let active = active.count();
    match active {
        0 => Some(false),
        _ if active == entities.len() => Some(true),
        _ => None,
    }
}

/// Turns the entities on or off, with everything below them.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `entities` - The selected entities. The last one is the main one.
fn activity_box(ui: &mut Ui, ctx: &mut PanelContext, entities: &[Entity]) {
    let is_active = activity(ctx.world, entities);
    let activates = is_active != Some(true);
    let label = if activates {
        tr("Enable the object")
    } else {
        tr("Disable the object")
    };
    if check_box(ui, label, is_active) {
        ctx.commands.act(&ActivateObjects {
            objects: entities.to_vec(),
            is_active: activates,
        });
    }
}

/// The icon, the name and the layer of what is selected, and what can be done with it.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `entities` - The selected entities. The last one is the main one.
fn title(ui: &mut Ui, ctx: &mut PanelContext, entities: &[Entity]) {
    let space = vec2(ui.available_width(), size::SEARCH);
    let (area, _) = ui.allocate_exact_size(space, Sense::hover());
    let icon = match entities {
        [entity] => ctx.looks.icon(ctx.world, *entity),
        _ => Icon::Group,
    };
    let first = Rect::from_center_size(
        area.left_center() + vec2(16.0, 0.0),
        vec2(size::CHECK_BOX, size::CHECK_BOX),
    );
    activity_box(&mut part(ui, first), ctx, entities);
    let center = area.left_center() + vec2(35.0, 0.0);
    icon.paint(ui, center, SMALL, Theme::of(ui).secondary);
    let fields = area
        .with_min_x(area.left() + 52.0)
        .with_max_x(area.right() - 34.0);
    let (name, layer) = fields.split_left_right_at_fraction(NAME_SHARE);
    let name = name.with_max_x(name.right() - size::GAP);
    match entities {
        [entity] => name_field(&mut part(ui, name), ctx, *entity),
        _ => {
            let count = tr_with("{count} objects", &[("count", &entities.len())]);
            part(ui, name).label(RichText::new(count).font(semibold(12.0)));
        }
    }
    layer_field(&mut part(ui, layer), ctx, entities);
    let button = area.with_min_x(area.right() - 28.0);
    let button = icon_button(
        &mut part(ui, button),
        Icon::Options,
        tr("Options of the object"),
    );
    menu(&button, |ui| {
        let duplicate = Entry::new(tr("Duplicate")).icon(Icon::Duplicate);
        if duplicate.show(ui).clicked() {
            let objects = entities.to_vec();
            ctx.commands.act(&DuplicateObjects { objects });
        }
        let delete = Entry::new(tr("Delete")).icon(Icon::Delete);
        if delete.show(ui).clicked() {
            let objects = entities.to_vec();
            ctx.commands.act(&DeleteObjects { objects });
        }
    });
}

/// A field for the name of an entity, which cannot be empty.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `entity` - The entity.
fn name_field(ui: &mut Ui, ctx: &mut PanelContext, entity: Entity) {
    let name = ctx.world.get::<Name>(entity).map(|name| name.0.clone());
    let name = name.unwrap_or_default();
    let problem = |name: &str| {
        name.trim()
            .is_empty()
            .then_some(tr("Give the object a name."))
    };
    if let Some(name) = text(ui, tr("Name"), &*name, problem) {
        ctx.commands.act(&RenameObject {
            object: Some(entity),
            name,
        });
    }
}

/// A part of the interface, where the controls go from left to right.
///
/// # Arguments
///
/// * `ui` - What it is a part of.
/// * `area` - The place that it takes.
fn part(ui: &mut Ui, area: Rect) -> Ui {
    let layout = Layout::left_to_right(Align::Center);
    ui.new_child(UiBuilder::new().max_rect(area).layout(layout))
}

/// The title of a component, with its menu, then its values.
///
/// What the user closes stays closed for the other entities.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `entities` - The selected entities. The last one is the main one.
/// * `component` - The component.
/// * `look` - How to show the component.
fn component_ui(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    entities: &[Entity],
    component: &ComponentDescriptor,
    look: Option<&ComponentLook>,
) {
    let is_enabled = |entity: &Entity| ctx.world.is_enabled(*entity, component.id) == Some(true);
    let is_enabled = entities.iter().any(is_enabled);
    let can_change = !is_enabled || look.is_none_or(|look| !look.is_always_on);
    let icon = look.map_or(Icon::Plugin, |look| look.icon);
    let id = Id::unique(("inspector", component.id));
    let title = header(
        ui,
        id,
        icon,
        ctx.looks.title(component),
        can_change.then_some(is_enabled),
    );
    if title.is_toggled {
        ctx.commands.act(&EnableComponents {
            objects: entities.to_vec(),
            component: component.id.to_owned(),
            is_enabled: !is_enabled,
        });
    }
    menu(&title.options, |ui| {
        component_menu(ui, ctx, entities, component);
    });
    if title.is_open {
        ui.add_space(2.0);
        ui.add_enabled_ui(is_enabled, |ui| {
            value_ui(ui, ctx, entities, component, look)
        });
    }
}

/// The menu of a component: its original values, copy, paste and remove.
///
/// A link has no original values: it needs another entity.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `entities` - The selected entities. The last one is the main one.
/// * `component` - The component.
fn component_menu(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    entities: &[Entity],
    component: &ComponentDescriptor,
) {
    let default = (component.default_value)().ok();
    let reset = Entry::new(tr("Original values")).icon(Icon::Reset);
    let reset = reset.enabled(default.is_some() && !component.is_relation());
    if reset.show(ui).clicked() {
        let value = default.unwrap_or_default();
        set_all(ctx, entities, component, "Reset {name}", value);
    }
    let copy = Entry::new(tr("Copy the values")).icon(Icon::Duplicate);
    let main = entities.last();
    if copy.show(ui).clicked()
        && let Some(Ok(value)) = main.and_then(|main| ctx.world.value(*main, component.id))
    {
        ctx.session.insert(Copied::new(component, value));
    }
    let copied = ctx.session.get::<Copied>();
    let copied = copied
        .and_then(|copied| copied.value_for(component))
        .cloned();
    let paste = Entry::new(tr("Paste the values")).enabled(copied.is_some());
    if paste.show(ui).clicked() {
        let value = copied.unwrap_or_default();
        set_all(ctx, entities, component, "Paste {name}", value);
    }
    let remove = Entry::new(tr("Remove")).icon(Icon::Delete);
    if remove.show(ui).clicked() {
        ctx.commands.act(&RemoveComponents {
            objects: entities.to_vec(),
            component: component.id.to_owned(),
        });
    }
}

/// Gives the same values to several objects.
///
/// # Arguments
///
/// * `ctx` - What the editor gives to the panel.
/// * `entities` - Those to change.
/// * `component` - The one to change.
/// * `label` - What it does to the component, in English, for the list of changes.
/// * `value` - All of its values.
fn set_all(
    ctx: &mut PanelContext,
    entities: &[Entity],
    component: &ComponentDescriptor,
    label: &str,
    value: Value,
) {
    let label = tr_with(label, &[("name", &ctx.looks.title(component))]);
    let change = SetComponents {
        objects: entities.to_vec(),
        component: component.id.to_owned(),
        values: vec![ActionSettings(value)],
    };
    ctx.commands.act_as(label, &change);
}

/// The fields of a component. What the user changes in the main entity is changed in
/// the others too.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `entities` - The selected entities. The last one is the main one.
/// * `component` - The component.
/// * `look` - How to show the component.
fn value_ui(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    entities: &[Entity],
    component: &ComponentDescriptor,
    look: Option<&ComponentLook>,
) {
    let values = entities
        .iter()
        .filter_map(|it| ctx.world.value(*it, component.id));
    let mut values: Vec<_> = match values.collect() {
        Ok(values) => values,
        Err(error) => return error_details(ui, &error, f32::INFINITY),
    };
    let before = values.clone();
    let Some((main, others)) = values.split_last_mut() else {
        return;
    };
    let mixed = differences(main, others);
    let default = (component.default_value)().ok();
    let info = Some((component.type_info)());
    let id = Id::unique(("inspector.fields", component.id));
    let options = Options::read(ui, ctx, id, look, main);
    let edit = fields::edit(ui, main, info, default.as_ref(), look, &mixed, &options);
    let links_scale = options.links_scale.get();
    let settings = ctx.session.get_or_default::<ToolSettings>();
    settings.links_scale = links_scale;
    let Some(edit) = edit else {
        return;
    };
    copy_change(main, others, &edit);
    if edit.change == Change::Filled && values == before {
        return;
    }
    if links_scale && let Some((path, axis)) = changed_axis(&edit, look) {
        keep_proportions(ctx, entities, &before, &mut values, &path, axis);
    }
    let change = SetComponents {
        objects: entities.to_vec(),
        component: component.id.to_owned(),
        values: values.into_iter().map(ActionSettings).collect(),
    };
    match edit.gesture {
        None => ctx.commands.act(&change),
        Some(gesture) => ctx.commands.act_during(gesture, &change),
    }
}

/// Gives to the others the part of a value that changed, and leaves the rest. Those that
/// do not have this part stay as they are.
///
/// # Arguments
///
/// * `changed` - The value that the user changed.
/// * `others` - The values that get the change.
/// * `edit` - What the user changed in it.
fn copy_change(changed: &Value, others: &mut [Value], edit: &Edit) {
    let Some(new) = changed.pointer(&edit.path) else {
        return;
    };
    let parts = others
        .iter_mut()
        .filter_map(|it| it.pointer_mut(&edit.path));
    match &edit.change {
        Change::Value => parts.for_each(|part| part.clone_from(new)),
        Change::Filled => {
            let empty = parts.filter(|part| part.is_null());
            empty.for_each(|part| part.clone_from(new));
        }
        Change::Angle(angle) => parts.for_each(|part| angle.set(part)),
        Change::Fields(names) => {
            let fields = parts.filter_map(Value::as_object_mut);
            fields.for_each(|fields| copy_fields(new, fields, names));
        }
        Change::List(change) => {
            let lists = parts.filter_map(Value::as_array_mut);
            lists.for_each(|items| change.apply(items));
        }
    }
}

/// Copies some of the fields of a structure.
///
/// # Arguments
///
/// * `from` - The structure that has the new values.
/// * `to` - The fields of the other one.
/// * `names` - The fields to copy.
fn copy_fields(from: &Value, to: &mut Map<String, Value>, names: &[String]) {
    for name in names {
        if let (Some(new), Some(old)) = (from.get(name), to.get_mut(name)) {
            old.clone_from(new);
        }
    }
}

/// Where the scale that changed is in the component, and which of its axes did.
///
/// # Arguments
///
/// * `edit` - What the user changed.
/// * `look` - How the component is shown.
fn changed_axis(edit: &Edit, look: Option<&ComponentLook>) -> Option<(String, usize)> {
    let (path, axis) = edit.path.rsplit_once('/')?;
    let is_scale = |field: &&FieldLook| {
        field.kind == FieldKind::Scale && path.strip_prefix('/') == Some(field.name)
    };
    look?.fields.iter().find(is_scale)?;
    Some((path.to_owned(), axis.parse().ok()?))
}

/// The other axes of the scale at `path` change as much as the one that did.
///
/// # Arguments
///
/// * `ctx` - What the panel can read and change.
/// * `entities` - The selected entities. The last one is the main one.
/// * `before` - The components before the change.
/// * `values` - The components after the change.
/// * `path` - Where the scale is in the component.
/// * `axis` - The axis that changed.
fn keep_proportions(
    ctx: &mut PanelContext,
    entities: &[Entity],
    before: &[Value],
    values: &mut [Value],
    path: &str,
    axis: usize,
) {
    let proportions = ctx.session.get_or_default::<Proportions>();
    proportions.keep_only(entities);
    for ((entity, old), new) in entities.iter().zip(before).zip(values) {
        let old = old.pointer(path).and_then(Value::as_array);
        let new = new.pointer_mut(path).and_then(Value::as_array_mut);
        if let (Some(old), Some(new)) = (old, new) {
            proportions.follow(*entity, old, new, axis);
        }
    }
}

/// A button with the components that can be added. Links are left out: they need another
/// entity, so they cannot be made from nothing.
///
/// # Arguments
///
/// * `ui` - Where to draw it.
/// * `ctx` - What the panel can read and change.
/// * `entities` - The selected entities. The last one is the main one.
/// * `present` - The components that all of them already have.
fn add_menu(ui: &mut Ui, ctx: &mut PanelContext, entities: &[Entity], present: &[&str]) {
    let button = Button::new(tr("Add a component")).icon(Icon::Add);
    ui.add_space(4.0);
    let (_, area) = ui.allocate_space(vec2(ui.available_width(), size::FIELD));
    let button = button
        .wide()
        .show(&mut part(ui, area.shrink2(vec2(4.0, 0.0))));
    menu(&button, |ui| {
        let missing = |it: &&ComponentDescriptor| !present.contains(&it.id) && !it.is_relation();
        let looks = ctx.looks;
        let missing = ctx.world.components().filter(missing);
        let missing = missing.map(|component| (component, looks.get(component.id)));
        let missing = missing.filter(is_visible);
        let is_in_menu = |look: Option<&ComponentLook>| look.is_none_or(|look| look.is_in_menu);
        let mut missing: Vec<_> = missing.filter(|(_, look)| is_in_menu(*look)).collect();
        missing.sort_by_key(|(component, _)| looks.title(component).to_lowercase());
        ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
            for (component, look) in missing {
                let icon = look.map_or(Icon::Plugin, |look| look.icon);
                if Entry::new(looks.title(component))
                    .icon(icon)
                    .show(ui)
                    .clicked()
                {
                    ctx.commands.act(&AddComponent {
                        objects: entities.to_vec(),
                        component: component.id.to_owned(),
                        ..AddComponent::default()
                    });
                }
            }
        });
    });
}
