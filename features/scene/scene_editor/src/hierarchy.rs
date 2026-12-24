use editor_api::egui::collapsing_header::CollapsingState;
use editor_api::egui::{Button, Key, Response, ScrollArea, Sense, Ui};
use editor_api::{Panel, PanelContext, WorldView};
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Batch, Command, Despawn, RemoveComponent, SetComponent, Spawn};
use scene_types::{GlobalTransform, Name, Transform};

/// The entities as a tree of parents and children.
pub struct Hierarchy;

impl Panel for Hierarchy {
    fn title(&self) -> &str {
        "Scene"
    }

    fn ui(&mut self, ui: &mut Ui, ctx: &mut PanelContext) {
        if ui.button("Add entity").clicked() {
            add_entity(ctx, None);
        }
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let is_root = |entity: &Entity| ctx.world.get::<ChildOf>(*entity).is_none();
            let roots: Vec<_> = ctx.world.entities().filter(is_root).collect();
            for root in roots {
                entity_ui(ui, ctx, root);
            }
            let empty = ui.available_size_before_wrap();
            let below = ui.allocate_response(empty, Sense::click());
            if below.clicked() {
                ctx.selection.clear();
            }
            if let Some(dropped) = below.dnd_release_payload::<Entity>() {
                move_to_root(ctx, *dropped);
            }
        });
        let delete = |ui: &Ui| {
            ui.ui_contains_pointer()
                && !ui.ctx().text_edit_focused()
                && ui.input(|input| input.key_pressed(Key::Delete))
        };
        if let Some(entity) = ctx.selection.entity().filter(|_| delete(ui)) {
            ctx.commands.run("Delete", Despawn(entity));
        }
    }
}

fn entity_ui(ui: &mut Ui, ctx: &mut PanelContext, entity: Entity) {
    let mut children = ctx.world.sources::<ChildOf>(entity).to_vec();
    // The order of the links changes when a child is removed and put back.
    children.sort_by_key(|child| child.index());
    if children.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(ui.spacing().indent);
            row(ui, ctx, entity);
        });
        return;
    }
    let id = ui.make_persistent_id(entity);
    let is_open = ctx.world.get::<ChildOf>(entity).is_none();
    CollapsingState::load_with_default_open(ui.ctx(), id, is_open)
        .show_header(ui, |ui| row(ui, ctx, entity))
        .body(|ui| {
            for child in children {
                entity_ui(ui, ctx, child);
            }
        });
}

fn row(ui: &mut Ui, ctx: &mut PanelContext, entity: Entity) {
    let name = name(ctx.world, entity);
    let label = ui.selectable_label(ctx.selection.contains(entity), name);
    let row = label.interact(Sense::click_and_drag());
    if row.clicked() || row.secondary_clicked() {
        ctx.selection.select(entity);
    }
    row.dnd_set_drag_payload(entity);
    if let Some(dropped) = row.dnd_release_payload::<Entity>() {
        move_to(ctx, *dropped, entity);
    }
    menu(&row, ctx, entity);
}

fn menu(row: &Response, ctx: &mut PanelContext, entity: Entity) {
    row.context_menu(|ui| {
        if ui.button("Add child").clicked() {
            add_entity(ctx, Some(entity));
        }
        let has_parent = ctx.world.get::<ChildOf>(entity).is_some();
        let to_root = ui.add_enabled(has_parent, Button::new("Move to the root"));
        if to_root.clicked() {
            move_to_root(ctx, entity);
        }
        if ui.button("Delete").clicked() {
            ctx.commands.run("Delete", Despawn(entity));
        }
    });
}

fn name(world: WorldView, entity: Entity) -> String {
    let name = world.get::<Name>(entity).map(|name| name.0.clone());
    let name = name.filter(|name| !name.is_empty());
    name.unwrap_or_else(|| format!("Entity {entity:?}"))
}

fn add_entity(ctx: &mut PanelContext, parent: Option<Entity>) {
    let name = Name("Entity".to_owned());
    let mut spawn = Spawn::default().with(&name).with(&Transform::default());
    if let Some(parent) = parent {
        spawn = spawn.with(&ChildOf(parent));
    }
    ctx.commands.run("Add entity", spawn);
}

fn move_to(ctx: &mut PanelContext, entity: Entity, parent: Entity) {
    let current = ctx.world.get::<ChildOf>(entity).map(|link| link.0);
    if entity == parent || current == Some(parent) {
        return;
    }
    let link = SetComponent::new(entity, &ChildOf(parent));
    change_parent(ctx, entity, Some(parent), Box::new(link));
}

fn move_to_root(ctx: &mut PanelContext, entity: Entity) {
    if ctx.world.get::<ChildOf>(entity).is_some() {
        let unlink = RemoveComponent::new::<ChildOf>(entity);
        change_parent(ctx, entity, None, Box::new(unlink));
    }
}

/// Also changes the transform, so that the entity stays at the same place.
fn change_parent(
    ctx: &mut PanelContext,
    entity: Entity,
    parent: Option<Entity>,
    link: Box<dyn Command>,
) {
    let mut changes = vec![link];
    if let Some(transform) = transform_under(ctx.world, entity, parent) {
        changes.push(Box::new(SetComponent::new(entity, &transform)));
    }
    ctx.commands.run("Move", Batch(changes));
}

/// `None` if the entity has no place, or if its parent is flat.
fn transform_under(world: WorldView, entity: Entity, parent: Option<Entity>) -> Option<Transform> {
    let place = world.get::<GlobalTransform>(entity)?.affine;
    let parent = parent.and_then(|parent| world.get::<GlobalTransform>(parent));
    let parent = parent.map(|place| place.affine).unwrap_or_default();
    let local = parent.inverse() * place;
    let (scale, rotation, translation) = local.to_scale_rotation_translation();
    let is_valid = local.is_finite() && rotation.is_finite();
    is_valid.then_some(Transform {
        translation,
        rotation,
        scale,
    })
}
