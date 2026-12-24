//! Shows the components of the selected entity. The fields come from their types, so
//! that every component can be edited, even without a panel of its own.

mod fields;
mod numbers;

use bevy_reflect::TypeInfo;
use editor_api::egui::collapsing_header::CollapsingState;
use editor_api::egui::{Id, RichText, ScrollArea, Ui};
use editor_api::{EditorPlugin, EditorRegistrar, Panel, PanelContext, Place, export_editor_plugin};
use engine_api::ecs::{ComponentDescriptor, Entity};
use engine_api::{EnableComponent, Manifest, RemoveComponent, SetComponent};
use fields::Edit;

#[derive(Default)]
struct InspectorEditor;

export_editor_plugin!(InspectorEditor);

impl EditorPlugin for InspectorEditor {
    fn manifest(&self) -> Manifest {
        Manifest::new("inspector_editor", env!("CARGO_PKG_VERSION"))
    }

    fn register(&self, registrar: &mut EditorRegistrar) {
        registrar.panel("inspector.entity", Place::Right, Inspector);
    }
}

struct Inspector;

impl Panel for Inspector {
    fn title(&self) -> &str {
        "Properties"
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let Some(entity) = ctx.selection.entity() else {
            ui.label("Nothing is selected.");
            return;
        };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let ids = ctx.world.components_of(entity);
            let components = ids.iter().filter_map(|id| ctx.world.component(id));
            let mut components: Vec<_> = components.collect();
            components.sort_by_key(|component| (component.is_relation(), component.id));
            for component in components {
                // Each entity has its own widgets: a text being written for one must
                // not go to another.
                let salt = (entity, component.id);
                ui.push_id(salt, |ui| component_ui(ui, ctx, entity, component));
            }
            add_menu(ui, ctx, entity, &ids);
        });
    }
}

fn component_ui(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    entity: Entity,
    component: &ComponentDescriptor,
) {
    // The same for every entity, so that what is closed stays so.
    let id = Id::unique(("inspector", component.id));
    CollapsingState::load_with_default_open(ui.ctx(), id, true)
        .show_header(ui, |ui| header(ui, ctx, entity, component))
        .body(|ui| value_ui(ui, ctx, entity, component));
}

fn header(ui: &mut Ui, ctx: &mut PanelContext, entity: Entity, component: &ComponentDescriptor) {
    let title = RichText::new(name(component)).strong();
    let mut enabled = ctx.world.is_enabled(entity, component.id) == Some(true);
    let toggle = ui.checkbox(&mut enabled, title);
    if toggle.on_hover_text(component.id).changed() {
        let action = if enabled { "Enable" } else { "Disable" };
        let command = EnableComponent {
            entity,
            component: component.id.to_owned(),
            enabled,
        };
        ctx.commands.run(label(action, component), command);
    }
    if ui.small_button("Remove").clicked() {
        let command = RemoveComponent {
            entity,
            component: component.id.to_owned(),
        };
        ctx.commands.run(label("Remove", component), command);
    }
}

fn value_ui(ui: &mut Ui, ctx: &mut PanelContext, entity: Entity, component: &ComponentDescriptor) {
    let mut value = match ctx.world.value(entity, component.id) {
        Some(Ok(value)) => value,
        Some(Err(error)) => {
            ui.label(error);
            return;
        }
        None => return,
    };
    let edit = fields::edit(ui, &mut value, Some((component.type_info)()));
    let command = SetComponent {
        entity,
        component: component.id.to_owned(),
        value,
    };
    let label = label("Change", component);
    match edit {
        None => {}
        Some(Edit::Done) => ctx.commands.run(label, command),
        Some(Edit::Dragged(widget)) => ctx.commands.drag(widget, label, command),
    }
}

fn add_menu(ui: &mut Ui, ctx: &mut PanelContext, entity: Entity, present: &[&str]) {
    ui.menu_button("Add component", |ui| {
        // A link needs another entity, so it cannot be made from nothing.
        let missing = |it: &&ComponentDescriptor| !present.contains(&it.id) && !it.is_relation();
        let mut addable: Vec<_> = ctx.world.components().filter(missing).collect();
        addable.sort_by_key(|component| name(component));
        for component in addable {
            if ui
                .button(name(component))
                .on_hover_text(component.id)
                .clicked()
            {
                add(ctx, entity, component);
            }
        }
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
    ctx.commands.run(label("Add", component), command);
}

/// Name of the Rust type.
fn name(component: &ComponentDescriptor) -> &'static str {
    let info: &'static TypeInfo = (component.type_info)();
    info.type_path_table().short_path()
}

fn label(action: &str, component: &ComponentDescriptor) -> String {
    format!("{action} {}", name(component))
}
