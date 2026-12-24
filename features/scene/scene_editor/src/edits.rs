//! What the user can do to the tree of entities.

use editor_api::{Commands, WorldView};
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Batch, Command, RemoveComponent, SetComponent, Spawn};
use scene_types::{GlobalTransform, Name, Transform};

pub fn add_entity(commands: &mut Commands, parent: Option<Entity>) {
    let name = Name("Objet".to_owned());
    let mut spawn = Spawn::default().with(&name).with(&Transform::default());
    if let Some(parent) = parent {
        spawn = spawn.with(&ChildOf(parent));
    }
    commands.run("Nouvel objet", spawn);
}

pub fn move_to(world: WorldView, commands: &mut Commands, entity: Entity, parent: Entity) {
    let current = world.get::<ChildOf>(entity).map(|link| link.0);
    if entity == parent || current == Some(parent) {
        return;
    }
    let link = SetComponent::new(entity, &ChildOf(parent));
    change_parent(world, commands, entity, Some(parent), Box::new(link));
}

pub fn move_to_root(world: WorldView, commands: &mut Commands, entity: Entity) {
    if world.get::<ChildOf>(entity).is_some() {
        let unlink = RemoveComponent::new::<ChildOf>(entity);
        change_parent(world, commands, entity, None, Box::new(unlink));
    }
}

/// Also changes the transform, so that the entity stays at the same place.
fn change_parent(
    world: WorldView,
    commands: &mut Commands,
    entity: Entity,
    parent: Option<Entity>,
    link: Box<dyn Command>,
) {
    let mut changes = vec![link];
    if let Some(transform) = transform_under(world, entity, parent) {
        changes.push(Box::new(SetComponent::new(entity, &transform)));
    }
    commands.run("Déplacer dans la hiérarchie", Batch(changes));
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
