//! What the user can do to the tree of entities.

use editor_api::{Commands, WorldView};
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{Batch, Command, DespawnAll, RemoveComponent, SetComponent, Spawn};
use scene_types::{GlobalTransform, Name, Transform};
use std::collections::HashSet;

pub fn add_entity(commands: &mut Commands, parent: Option<Entity>) {
    let name = Name("Objet".to_owned());
    let mut spawn = Spawn::default().with(&name).with(&Transform::default());
    if let Some(parent) = parent {
        spawn = spawn.with(&ChildOf(parent));
    }
    commands.run("Nouvel objet", spawn);
}

pub fn delete(commands: &mut Commands, entities: &[Entity]) {
    commands.run("Supprimer", DespawnAll(entities.to_vec()));
}

/// Puts entities below another one, or at the root. They stay at the same place.
pub fn move_to(
    world: WorldView,
    commands: &mut Commands,
    entities: &[Entity],
    parent: Option<Entity>,
) {
    let moved = without_children(world, entities).into_iter();
    let moved =
        moved.filter(|entity| Some(*entity) != parent && parent_of(world, *entity) != parent);
    let changes = moved.map(|entity| Batch(change_parent(world, entity, parent)));
    run_all(commands, "Déplacer dans la hiérarchie", changes);
}

fn change_parent(
    world: WorldView,
    entity: Entity,
    parent: Option<Entity>,
) -> Vec<Box<dyn Command>> {
    let mut changes: Vec<Box<dyn Command>> = vec![match parent {
        Some(parent) => Box::new(SetComponent::new(entity, &ChildOf(parent))),
        None => Box::new(RemoveComponent::new::<ChildOf>(entity)),
    }];
    if let Some(transform) = transform_under(world, entity, parent) {
        changes.push(Box::new(SetComponent::new(entity, &transform)));
    }
    changes
}

/// Makes several changes that the user sees as one.
fn run_all<C: Command + 'static>(
    commands: &mut Commands,
    label: &str,
    changes: impl Iterator<Item = C>,
) {
    let changes: Vec<_> = changes.map(|it| Box::new(it) as Box<dyn Command>).collect();
    if !changes.is_empty() {
        commands.run(label, Batch(changes));
    }
}

/// Leaves out the entities that go along with another one, being below it.
fn without_children(world: WorldView, entities: &[Entity]) -> Vec<Entity> {
    let all: HashSet<_> = entities.iter().copied().collect();
    let is_below = |entity: &Entity| ancestors(world, *entity).any(|it| all.contains(&it));
    let tops = entities.iter().filter(|entity| !is_below(entity));
    tops.copied().collect()
}

/// The parent of an entity, then the parent of the parent, and so on.
pub fn ancestors(world: WorldView, entity: Entity) -> impl Iterator<Item = Entity> {
    std::iter::successors(parent_of(world, entity), move |it| parent_of(world, *it))
}

pub fn parent_of(world: WorldView, entity: Entity) -> Option<Entity> {
    world.get::<ChildOf>(entity).map(|link| link.0)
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
