//! Shows the components of the selected entity. The fields come from their types, so
//! that every component can be edited, even without a panel of its own.

mod fields;
mod numbers;

use bevy_reflect::TypeInfo;
use editor_api::egui::{Align, Id, Layout, Rect, ScrollArea, Sense, Ui, UiBuilder, vec2};
use editor_api::ui_kit::{
    Button, Entry, Icon, SMALL, Theme, empty_state, error_details, header, icon_button, menu, size,
    text,
};
use editor_api::{
    ComponentLook, EditorPlugin, EditorRegistrar, Panel, PanelContext, Place, export_editor_plugin,
};
use engine_api::ecs::{ComponentDescriptor, Entity};
use engine_api::{Despawn, EnableComponent, Manifest, RemoveComponent, SetComponent};
use fields::Edit;
use scene_types::Name;

#[derive(Default)]
struct InspectorEditor;

export_editor_plugin!(InspectorEditor);

impl EditorPlugin for InspectorEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("inspector_editor", env!("CARGO_PKG_VERSION")).depends_on("scene")
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.panel("inspector.entity", Place::Right, Inspector);
    }
}

struct Inspector;

impl Panel for Inspector {
    fn title(&self) -> &str {
        "Propriétés"
    }

    fn icon(&self) -> Icon {
        Icon::Transform
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let Some(entity) = ctx.selection.entity() else {
            let help = "Cliquez sur un objet dans la vue 3D ou la hiérarchie pour modifier \
                        ses propriétés.";
            empty_state(ui, Icon::Select, "Rien n'est sélectionné", help);
            return;
        };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // Each entity has its own controls: a text being written for one must not
            // go to another.
            ui.push_id(entity, |ui| entity_ui(ui, ctx, entity));
        });
    }
}

fn entity_ui(ui: &mut Ui, ctx: &mut PanelContext, entity: Entity) {
    title(ui, ctx, entity);
    ui.add_space(6.0);
    let ids = ctx.world.components_of(entity);
    let looks = ctx.looks;
    let components = ids.iter().filter_map(|id| ctx.world.component(id));
    let components = components.map(|component| (component, looks.get(component.id)));
    let mut components: Vec<_> = components.filter(is_visible).collect();
    components.sort_by_key(|(component, look)| {
        let is_first = look.is_some_and(|look| look.is_always_on);
        (!is_first, component.is_relation(), component.id)
    });
    for (component, look) in components {
        ui.push_id(component.id, |ui| {
            component_ui(ui, ctx, entity, component, look);
        });
        ui.add_space(6.0);
    }
    add_menu(ui, ctx, entity, &ids);
    ui.add_space(12.0);
}

fn is_visible((_, look): &(&ComponentDescriptor, Option<&ComponentLook>)) -> bool {
    look.is_none_or(|look| !look.is_hidden)
}

/// The icon and the name of the entity, and what can be done with it.
fn title(ui: &mut Ui, ctx: &mut PanelContext, entity: Entity) {
    let space = vec2(ui.available_width(), size::SEARCH);
    let (area, _) = ui.allocate_exact_size(space, Sense::hover());
    let icon = ctx.looks.icon(ctx.world, entity);
    let center = area.left_center() + vec2(24.0, 0.0);
    icon.paint(ui, center, SMALL, Theme::of(ui).secondary);
    let name = ctx.world.get::<Name>(entity).map(|name| name.0.clone());
    let name = name.unwrap_or_default();
    let field = area
        .with_min_x(area.left() + 52.0)
        .with_max_x(area.right() - 34.0);
    let problem = |name: &str| name.trim().is_empty().then_some("Donnez un nom à l'objet.");
    if let Some(name) = text(&mut part(ui, field), "Nom", &name, problem) {
        let command = SetComponent::new(entity, &Name(name));
        ctx.commands.run("Renommer", command);
    }
    let button = area.with_min_x(area.right() - 28.0);
    let button = icon_button(&mut part(ui, button), Icon::Options, "Options de l'objet");
    menu(&button, |ui| {
        let delete = Entry::new("Supprimer").icon(Icon::Delete);
        if delete.show(ui).clicked() {
            ctx.commands.run("Supprimer", Despawn(entity));
        }
    });
}

fn part(ui: &mut Ui, area: Rect) -> Ui {
    let layout = Layout::left_to_right(Align::Center);
    ui.new_child(UiBuilder::new().max_rect(area).layout(layout))
}

fn component_ui(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    entity: Entity,
    component: &ComponentDescriptor,
    look: Option<&ComponentLook>,
) {
    let is_enabled = ctx.world.is_enabled(entity, component.id) == Some(true);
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
        let action = if is_enabled { "Désactiver" } else { "Activer" };
        let command = EnableComponent {
            entity,
            component: component.id.to_owned(),
            enabled: !is_enabled,
        };
        ctx.commands.run(label(action, component), command);
    }
    menu(&title.options, |ui| {
        component_menu(ui, ctx, entity, component);
    });
    if title.is_open {
        ui.add_space(2.0);
        ui.add_enabled_ui(is_enabled, |ui| value_ui(ui, ctx, entity, component, look));
    }
}

fn component_menu(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    entity: Entity,
    component: &ComponentDescriptor,
) {
    let default = (component.default_value)().ok();
    let reset = Entry::new("Valeurs d'origine").icon(Icon::Reset);
    // A link has none: it needs another entity.
    let reset = reset.enabled(default.is_some() && !component.is_relation());
    if reset.show(ui).clicked() {
        let command = SetComponent {
            entity,
            component: component.id.to_owned(),
            value: default.unwrap_or_default(),
        };
        ctx.commands.run(label("Rétablir", component), command);
    }
    let remove = Entry::new("Retirer").icon(Icon::Delete);
    if remove.show(ui).clicked() {
        let command = RemoveComponent {
            entity,
            component: component.id.to_owned(),
        };
        ctx.commands.run(label("Retirer", component), command);
    }
}

fn value_ui(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    entity: Entity,
    component: &ComponentDescriptor,
    look: Option<&ComponentLook>,
) {
    let mut value = match ctx.world.value(entity, component.id) {
        Some(Ok(value)) => value,
        Some(Err(error)) => return error_details(ui, &error, f32::INFINITY),
        None => return,
    };
    let default = (component.default_value)().ok();
    let info = Some((component.type_info)());
    let edit = fields::edit(ui, &mut value, info, default.as_ref(), look);
    let command = SetComponent {
        entity,
        component: component.id.to_owned(),
        value,
    };
    let label = label("Modifier", component);
    match edit {
        None => {}
        Some(Edit::Done) => ctx.commands.run(label, command),
        Some(Edit::Dragged(widget)) => ctx.commands.drag(widget, label, command),
    }
}

fn add_menu(ui: &mut Ui, ctx: &mut PanelContext, entity: Entity, present: &[&str]) {
    let button = Button::new("Ajouter un composant").icon(Icon::Add);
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
                    add(ctx, entity, component);
                }
            }
        });
    });
}

fn add(ctx: &mut PanelContext, entity: Entity, component: &ComponentDescriptor) {
    // Without a default value, applying the command tells what is wrong.
    let value = (component.default_value)().unwrap_or_default();
    let command = SetComponent {
        entity,
        component: component.id.to_owned(),
        value,
    };
    ctx.commands.run(label("Ajouter", component), command);
}

/// Name of the Rust type.
fn name(component: &ComponentDescriptor) -> &'static str {
    let info: &'static TypeInfo = (component.type_info)();
    info.type_path_table().short_path()
}

fn label(action: &str, component: &ComponentDescriptor) -> String {
    format!("{action} {}", name(component))
}
