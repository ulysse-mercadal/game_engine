//! Shows the components of the selected entities. The fields come from their types, so
//! that every component can be edited, even without a panel of its own.

mod clipboard;
mod fields;
mod file;
mod first_value;
mod layer;
mod list_change;
mod numbers;
mod proportions;

use asset_editor_types::AssetKinds;
use bevy_reflect::TypeInfo;
use clipboard::Copied;
use editor_api::egui::{Align, Id, Layout, Rect, RichText, ScrollArea, Sense, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{
    Button, Entry, Icon, Language, SMALL, Theme, check_box, empty_state, error_details, header,
    icon_button, menu, semibold, size, text, tr, tr_with,
};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, FieldKind, FieldLook, Panel, PanelContext, Place,
    WorldView, export_editor_plugin,
};
use engine_api::ecs::{ComponentDescriptor, Entity, Value};
use engine_api::{
    Batch, Command, DespawnAll, Duplicate, EnableComponent, Manifest, RemoveComponent, SetComponent,
};
use fields::{Change, Edit, FieldChoices, Options, differences};
use file::FileChoices;
use layer::layer_field;
use proportions::Proportions;
use scene_editor_types::{ToolSettings, is_inactive, layer_names, set_active};
use scene_types::Name;
use std::cell::Cell;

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
    }
}

/// Comparing more objects than this at each frame would be slow.
const MAX_ENTITIES: usize = 500;

struct Inspector;

impl Panel for Inspector {
    fn title(&self) -> &str {
        "Properties"
    }

    fn icon(&self) -> Icon {
        Icon::Transform
    }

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
            // Each entity has its own controls: a text being written for one must not
            // go to another.
            ui.push_id(main, |ui| entities_ui(ui, ctx, &entities));
        });
    }
}

/// Shows the values of the last entity, the main one. What the user changes is changed
/// for all of them.
fn entities_ui(ui: &mut Ui, ctx: &mut PanelContext, entities: &[Entity]) {
    title(ui, ctx, entities);
    ui.add_space(4.0);
    placement(ui, ctx, entities);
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
fn shared_components(world: WorldView, entities: &[Entity]) -> Vec<&'static str> {
    let mut entities = entities.iter().map(|entity| world.components_of(*entity));
    let mut shared = entities.next_back().unwrap_or_default();
    for present in entities {
        shared.retain(|component| present.contains(component));
    }
    shared
}

fn is_visible((_, look): &(&ComponentDescriptor, Option<&ComponentLook>)) -> bool {
    look.is_none_or(|look| !look.is_hidden)
}

/// Whether the entities themselves are active, rather than their parents. `None` if some
/// are and others are not.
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
fn activity_box(ui: &mut Ui, ctx: &mut PanelContext, entities: &[Entity]) {
    let is_active = activity(ctx.world, entities);
    let activates = is_active != Some(true);
    let label = if activates {
        tr("Enable the object")
    } else {
        tr("Disable the object")
    };
    if check_box(ui, label, is_active) {
        set_active(ctx.world, ctx.commands, entities, activates);
    }
}

/// The icon and the name of what is selected, and what can be done with it.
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
    let field = beside_icon(area);
    match entities {
        [entity] => name_field(&mut part(ui, field), ctx, *entity),
        _ => {
            let count = tr_with("{count} objects", &[("count", &entities.len())]);
            part(ui, field).label(RichText::new(count).font(semibold(12.0)));
        }
    }
    let button = area.with_min_x(area.right() - 28.0);
    let button = icon_button(
        &mut part(ui, button),
        Icon::Options,
        tr("Options of the object"),
    );
    menu(&button, |ui| {
        let duplicate = Entry::new(tr("Duplicate")).icon(Icon::Duplicate);
        if duplicate.show(ui).clicked() {
            let duplicate = Duplicate(entities.to_vec());
            ctx.commands.run(tr("Duplicate"), duplicate);
        }
        let delete = Entry::new(tr("Delete")).icon(Icon::Delete);
        if delete.show(ui).clicked() {
            let delete = DespawnAll(entities.to_vec());
            ctx.commands.run(tr("Delete"), delete);
        }
    });
}

/// What the entities belong to, below their name.
fn placement(ui: &mut Ui, ctx: &mut PanelContext, entities: &[Entity]) {
    let space = vec2(ui.available_width(), size::FIELD);
    let (area, _) = ui.allocate_exact_size(space, Sense::hover());
    layer_field(&mut part(ui, beside_icon(area)), ctx, entities);
}

/// Between the icon and the button of the title.
fn beside_icon(line: Rect) -> Rect {
    line.with_min_x(line.left() + 52.0)
        .with_max_x(line.right() - 34.0)
}

fn name_field(ui: &mut Ui, ctx: &mut PanelContext, entity: Entity) {
    let name = ctx.world.get::<Name>(entity).map(|name| name.0.clone());
    let name = name.unwrap_or_default();
    let problem = |name: &str| {
        name.trim()
            .is_empty()
            .then_some(tr("Give the object a name."))
    };
    if let Some(name) = text(ui, tr("Name"), &*name, problem) {
        let command = SetComponent::new(entity, &Name(name));
        ctx.commands.run(tr("Rename"), command);
    }
}

fn part(ui: &mut Ui, area: Rect) -> Ui {
    let layout = Layout::left_to_right(Align::Center);
    ui.new_child(UiBuilder::new().max_rect(area).layout(layout))
}

/// Makes the same change to several entities. The user sees it as one.
fn run_all<C: Command + 'static>(
    ctx: &mut PanelContext,
    label: impl Into<String>,
    changes: impl Iterator<Item = C>,
) {
    ctx.commands.run(label, Batch::of(changes));
}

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
    // The same for every entity, so that what is closed stays so.
    let id = Id::unique(("inspector", component.id));
    let title = header(
        ui,
        id,
        icon,
        name(component),
        can_change.then_some(is_enabled),
    );
    if title.is_toggled {
        let action = if is_enabled {
            tr("Disable")
        } else {
            tr("Enable")
        };
        let changes = entities.iter().map(|entity| EnableComponent {
            entity: *entity,
            component: component.id.to_owned(),
            enabled: !is_enabled,
        });
        run_all(ctx, label(action, component), changes);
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

fn component_menu(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    entities: &[Entity],
    component: &ComponentDescriptor,
) {
    let default = (component.default_value)().ok();
    let reset = Entry::new(tr("Original values")).icon(Icon::Reset);
    // A link has none: it needs another entity.
    let reset = reset.enabled(default.is_some() && !component.is_relation());
    if reset.show(ui).clicked() {
        let value = default.unwrap_or_default();
        set_all(ctx, entities, component, tr("Reset"), &value);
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
        set_all(ctx, entities, component, tr("Paste"), &value);
    }
    let remove = Entry::new(tr("Remove")).icon(Icon::Delete);
    if remove.show(ui).clicked() {
        let changes = entities.iter().map(|entity| RemoveComponent {
            entity: *entity,
            component: component.id.to_owned(),
        });
        run_all(ctx, label(tr("Remove"), component), changes);
    }
}

fn set_all(
    ctx: &mut PanelContext,
    entities: &[Entity],
    component: &ComponentDescriptor,
    action: &str,
    value: &Value,
) {
    let changes = entities.iter().map(|entity| SetComponent {
        entity: *entity,
        component: component.id.to_owned(),
        value: value.clone(),
    });
    run_all(ctx, label(action, component), changes);
}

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
    let files = FileChoices::read(ui, ctx, look, main);
    let settings = ctx.session.get_or_default::<ToolSettings>();
    let options = Options {
        angle_step: settings.steps().map(|steps| f64::from(steps.angle)),
        links_scale: Cell::new(settings.links_scale),
        layers: layer_names(ctx.world),
        files,
        choices: choices(ctx.world, look),
    };
    let default = default.as_ref();
    let edit = fields::edit(ui, main, info, default, look, &mixed, &options);
    settings.links_scale = options.links_scale.get();
    let Some(edit) = edit else {
        return;
    };
    copy_change(main, others, &edit);
    if options.links_scale.get()
        && let Some((path, axis)) = changed_axis(&edit, look)
    {
        keep_proportions(ctx, entities, &before, &mut values, &path, axis);
    }
    let changes = entities.iter().zip(values);
    let changes = Batch::of(changes.map(|(entity, value)| SetComponent {
        entity: *entity,
        component: component.id.to_owned(),
        value,
    }));
    let label = label(tr("Change"), component);
    match edit.gesture {
        None => ctx.commands.run(label, changes),
        Some(gesture) => ctx.commands.drag(gesture, label, changes),
    }
}

/// Gives to the others the part of a value that changed, and leaves the rest. Those that
/// do not have this part stay as they are.
fn copy_change(changed: &Value, others: &mut [Value], edit: &Edit) {
    let Some(new) = changed.pointer(&edit.path) else {
        return;
    };
    let parts = others
        .iter_mut()
        .filter_map(|it| it.pointer_mut(&edit.path));
    match &edit.change {
        Change::Value => parts.for_each(|part| part.clone_from(new)),
        Change::Angle(angle) => parts.for_each(|part| angle.set(part)),
        Change::List(change) => {
            let lists = parts.filter_map(Value::as_array_mut);
            lists.for_each(|items| change.apply(items));
        }
    }
}

/// Where the scale that changed is in the component, and which of its axes did.
fn changed_axis(edit: &Edit, look: Option<&ComponentLook>) -> Option<(String, usize)> {
    let (path, axis) = edit.path.rsplit_once('/')?;
    let is_scale = |field: &&FieldLook| {
        field.kind == FieldKind::Scale && path.strip_prefix('/') == Some(field.name)
    };
    look?.fields.iter().find(is_scale)?;
    Some((path.to_owned(), axis.parse().ok()?))
}

/// The other axes of the scale at `path` change as much as the one that did.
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

fn add_menu(ui: &mut Ui, ctx: &mut PanelContext, entities: &[Entity], present: &[&str]) {
    let button = Button::new(tr("Add a component")).icon(Icon::Add);
    ui.add_space(4.0);
    let (_, area) = ui.allocate_space(vec2(ui.available_width(), size::FIELD));
    let button = button
        .wide()
        .show(&mut part(ui, area.shrink2(vec2(4.0, 0.0))));
    menu(&button, |ui| {
        // A link needs another entity, so it cannot be made from nothing.
        let missing = |it: &&ComponentDescriptor| !present.contains(&it.id) && !it.is_relation();
        let looks = ctx.looks;
        let missing = ctx.world.components().filter(missing);
        let missing = missing.map(|component| (component, looks.get(component.id)));
        let mut missing: Vec<_> = missing.filter(is_visible).collect();
        missing.sort_by_key(|(component, _)| name(component));
        ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
            for (component, look) in missing {
                let icon = look.map_or(Icon::Plugin, |look| look.icon);
                if Entry::new(name(component)).icon(icon).show(ui).clicked() {
                    add(ctx, entities, component);
                }
            }
        });
    });
}

/// Those that already have the component keep its value.
fn add(ctx: &mut PanelContext, entities: &[Entity], component: &ComponentDescriptor) {
    let is_missing = |entity: &Entity| !ctx.world.components_of(*entity).contains(&component.id);
    let entities: Vec<_> = entities.iter().copied().filter(is_missing).collect();
    // Without a default value, applying the command tells what is wrong.
    let value = (component.default_value)().unwrap_or_default();
    set_all(ctx, &entities, component, tr("Add"), &value);
}

/// Name of the Rust type.
fn name(component: &ComponentDescriptor) -> &'static str {
    let info: &'static TypeInfo = (component.type_info)();
    info.type_path_table().short_path()
}

fn label(action: &str, component: &ComponentDescriptor) -> String {
    format!("{action} {}", name(component))
}

/// What the texts of a component can be, even those inside of a structure.
///
/// # Arguments
///
/// * `world` - where to look
/// * `look` - the one of the component
fn choices(world: WorldView, look: Option<&ComponentLook>) -> Vec<FieldChoices> {
    let mut found = Vec::new();
    let mut waiting: Vec<_> = look.into_iter().flat_map(|look| &look.fields).collect();
    while let Some(field) = waiting.pop() {
        waiting.extend(&field.fields);
        if let Some(choices) = field.choices {
            found.push(FieldChoices {
                name: field.name,
                label: field.label,
                all: choices(world),
            });
        }
    }
    found
}
