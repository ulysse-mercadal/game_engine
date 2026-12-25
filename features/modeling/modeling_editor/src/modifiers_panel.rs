use crate::objects::{self, OwnMeshes, Quiet};
use edit_mesh_types::EditableMesh;
use editor_api::egui::{RichText, ScrollArea, Ui};
use editor_api::ui_kit::{
    Button, Entry, Icon, Theme, caption, empty_state, error_details, header, menu, tr,
};
use editor_api::{Panel, PanelContext, WorldView};
use engine_api::ecs::{ChildOf, Entity, Value};
use engine_api::{Batch, Command, Despawn, EnableComponent, Extensions, SetComponent, Spawn};
use inspector_editor_types::{About, edit_value};
use modeling_editor_types::{ModifierLook, ModifierLooks};
use modeling_types::{
    ApplyModifier, MeshFile, MeshFiles, ModifiedMeshes, Modifiers, StackedModifier,
};
use scene_types::Name;

/// The height of what a plugin says about an error.
const ERROR_ROOM: f32 = 80.0;

/// The changes to the mesh that stay changeable, from the first one that is applied.
pub struct ModifiersPanel;

/// A modifier of the object that is shown.
struct Shown {
    entity: Entity,
    look: ModifierLook,
    order: i32,
}

/// What the user asked for in the menu of a modifier.
enum Asked {
    Up,
    Down,
    Apply,
    Remove,
}

impl Panel for ModifiersPanel {
    fn title(&self) -> &str {
        "Modifiers"
    }

    fn icon(&self) -> Icon {
        Icon::Modifier
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        let object = ctx.selection.main();
        let object = object.filter(|object| objects::can_edit(ctx.world, *object));
        let Some(object) = object else {
            let help = tr("Select an object that has a mesh to change its shape.");
            return empty_state(ui, Icon::Modifier, tr("No mesh is selected"), help);
        };
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.push_id(object, |ui| of_object(ui, ctx, object));
        });
    }
}

fn of_object(ui: &mut Ui, ctx: &mut PanelContext, object: Entity) {
    if ctx.world.get::<EditableMesh>(object).is_none() {
        caption(
            ui,
            tr("This mesh comes from a file. Modifiers need one of their own."),
        );
        ui.add_space(4.0);
        let button = Button::new(tr("Make the mesh editable")).wide();
        if button.show(ui).clicked() {
            objects::make_editable(ctx.world, ctx.commands, object);
        }
        return;
    }
    if let Some(error) = file_error(ctx.world, object) {
        error_details(ui, &error, ERROR_ROOM);
        return;
    }
    if objects::is_shared(ctx.world, object) {
        shared_mesh(ui, ctx, object);
    }
    let shown = modifiers(ctx, object);
    add_menu(ui, ctx, object, &shown);
    ui.add_space(8.0);
    for (index, modifier) in shown.iter().enumerate() {
        ui.push_id(modifier.entity, |ui| {
            if let Some(asked) = modifier_ui(ui, ctx, object, modifier, index, shown.len()) {
                run(ctx, &shown, index, asked);
            }
        });
        ui.add_space(6.0);
    }
}

/// Offers to change this object alone.
fn shared_mesh(ui: &mut Ui, ctx: &mut PanelContext, object: Entity) {
    caption(
        ui,
        tr("Other objects have the same mesh, and change with it."),
    );
    ui.add_space(4.0);
    let label = tr("Give it its own mesh");
    if Button::new(label).wide().show(ui).clicked() {
        ctx.commands.run(label, OwnMeshes(vec![object]));
    }
    ui.add_space(4.0);
}

fn file_error(world: WorldView, object: Entity) -> Option<String> {
    let path = &world.get::<EditableMesh>(object)?.path;
    let files = world.resource::<MeshFiles>()?;
    match files.0.get(path) {
        Some(MeshFile::Failed(error)) if crate::state::stored(world, path).is_none() => {
            Some(format!("{path}\n{error}"))
        }
        _ => None,
    }
}

/// Those that some plugin knows how to show, in order.
fn modifiers(ctx: &PanelContext, object: Entity) -> Vec<Shown> {
    let looks = looks(ctx.extensions);
    let children = ctx.world.sources::<ChildOf>(object).iter();
    let shown = children.filter_map(|child| {
        let order = ctx.world.get::<StackedModifier>(*child)?.order;
        let components = ctx.world.components_of(*child);
        let look = looks
            .iter()
            .find(|look| components.contains(&look.component))?;
        Some(Shown {
            entity: *child,
            look: look.clone(),
            order,
        })
    });
    let mut shown: Vec<_> = shown.collect();
    shown.sort_by_key(|it| (it.order, it.entity));
    shown
}

fn looks(extensions: &Extensions) -> Vec<ModifierLook> {
    let looks = extensions.get::<ModifierLooks>();
    looks
        .filter_map(|look| look.call(ModifierLook::clone))
        .collect()
}

fn add_menu(ui: &mut Ui, ctx: &mut PanelContext, object: Entity, shown: &[Shown]) {
    let button = Button::new(tr("Add a modifier")).icon(Icon::Add).wide();
    menu(&button.show(ui), |ui| {
        // Those whose plugin runs.
        let known = known(ctx.world);
        let mut looks = looks(ctx.extensions);
        looks.retain(|look| known.contains(&look.component));
        let mut groups: Vec<&str> = Vec::new();
        for look in &looks {
            if !groups.contains(&look.group) {
                groups.push(look.group);
            }
        }
        for group in groups {
            let title = RichText::new(tr(group)).small();
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                ui.label(title.color(Theme::of(ui).muted));
            });
            for look in looks.iter().filter(|look| look.group == group) {
                let icon = ctx.looks.get(look.component);
                let icon = icon.map_or(Icon::Modifier, |look| look.icon);
                if Entry::new(tr(look.label)).icon(icon).show(ui).clicked() {
                    let order = shown.last().map_or(0, |last| last.order + 1);
                    add(ctx, object, look, order);
                }
            }
        }
    });
}

fn known(world: WorldView) -> Vec<&'static str> {
    let Some(extensions) = world.resource::<Extensions>() else {
        return Vec::new();
    };
    let kinds = extensions.get::<Modifiers>();
    kinds
        .filter_map(|kind| kind.call(|kind| kind.component()))
        .collect()
}

fn add(ctx: &mut PanelContext, object: Entity, look: &ModifierLook, order: i32) {
    let label = tr(look.label);
    let mut modifier = Spawn::default()
        .with(&Name(label.to_owned()))
        .with(&ChildOf(object))
        .with(&StackedModifier { order });
    let settings = Value::Object(Default::default());
    modifier.0.push((look.component.to_owned(), settings));
    ctx.commands.run(
        tr("Add a modifier"),
        Quiet(Box::new(modifier), vec![object]),
    );
}

fn modifier_ui(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    object: Entity,
    modifier: &Shown,
    index: usize,
    count: usize,
) -> Option<Asked> {
    let Shown { entity, look, .. } = modifier;
    let component = look.component;
    let settings_look = ctx.looks.get(component);
    let icon = settings_look.map_or(Icon::Modifier, |look| look.icon);
    let is_enabled = ctx.world.is_enabled(*entity, component) == Some(true);
    let id = ui.scope_id().with("modifier");
    let title = header(ui, id, icon, tr(look.label), Some(is_enabled));
    if title.is_toggled {
        let label = if is_enabled {
            tr("Disable")
        } else {
            tr("Enable")
        };
        let change = EnableComponent {
            entity: *entity,
            component: component.to_owned(),
            enabled: !is_enabled,
        };
        ctx.commands
            .run(label, Quiet(Box::new(change), vec![object]));
    }
    // The result cannot be the mesh of the others too.
    let can_apply = is_enabled && !objects::is_shared(ctx.world, object);
    let mut asked = None;
    menu(&title.options, |ui| {
        let lines = [
            (tr("Move up"), Icon::ChevronUp, index > 0, Asked::Up),
            (
                tr("Move down"),
                Icon::ChevronDown,
                index + 1 < count,
                Asked::Down,
            ),
            (tr("Apply"), Icon::Check, can_apply, Asked::Apply),
            (tr("Remove"), Icon::Delete, true, Asked::Remove),
        ];
        for (label, icon, is_possible, action) in lines {
            let line = Entry::new(label).icon(icon).enabled(is_possible);
            if line.show(ui).clicked() {
                asked = Some(action);
            }
        }
    });
    if title.is_open {
        ui.add_space(2.0);
        if let Some(error) = error_of(ctx.world, object, *entity) {
            error_details(ui, &error, ERROR_ROOM);
            ui.add_space(2.0);
        }
        ui.add_enabled_ui(is_enabled, |ui| fields(ui, ctx, object, *entity, component));
    }
    asked
}

fn error_of(world: WorldView, object: Entity, modifier: Entity) -> Option<String> {
    let meshes = world.resource::<ModifiedMeshes>()?;
    meshes.0.get(&object)?.errors.get(&modifier).cloned()
}

fn fields(
    ui: &mut Ui,
    ctx: &mut PanelContext,
    object: Entity,
    modifier: Entity,
    component: &'static str,
) {
    let Some(descriptor) = ctx.world.component(component) else {
        return;
    };
    let mut value = match ctx.world.value(modifier, component) {
        Some(Ok(value)) => value,
        Some(Err(error)) => return error_details(ui, &error, ERROR_ROOM),
        None => return,
    };
    let about = About {
        component: descriptor,
        look: ctx.looks.get(component),
    };
    let Some(change) = edit_value(ui, ctx, &mut value, about) else {
        return;
    };
    let set = SetComponent {
        entity: modifier,
        component: component.to_owned(),
        value,
    };
    let set = Quiet(Box::new(set), vec![object]);
    let label = tr("Change a modifier");
    match change.gesture {
        Some(gesture) => ctx.commands.drag(gesture, label, set),
        None => ctx.commands.run(label, set),
    }
}

fn run(ctx: &mut PanelContext, shown: &[Shown], index: usize, asked: Asked) {
    let Some(object) = ctx.selection.main() else {
        return;
    };
    let entity = shown[index].entity;
    let (label, command): (_, Box<dyn Command>) = match asked {
        Asked::Up => (tr("Move up"), swapped(shown, index - 1)),
        Asked::Down => (tr("Move down"), swapped(shown, index)),
        Asked::Apply => (tr("Apply"), Box::new(ApplyModifier(entity))),
        Asked::Remove => (tr("Remove"), Box::new(Despawn(entity))),
    };
    ctx.commands.run(label, Quiet(command, vec![object]));
}

/// Exchanges a modifier with the next one. Every one gets a new number, since two of them can
/// have the same after a copy.
fn swapped(shown: &[Shown], index: usize) -> Box<dyn Command> {
    let mut entities: Vec<_> = shown.iter().map(|it| it.entity).collect();
    entities.swap(index, index + 1);
    let changes = (0..).zip(entities);
    let changes =
        changes.map(|(order, entity)| SetComponent::new(entity, &StackedModifier { order }));
    Box::new(Batch::of(changes))
}
