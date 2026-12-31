//! What the user can do to the tree of entities.

use crate::{ancestors, parent_of};
use bevy_reflect::Reflect;
use editor_api::ui_kit::tr;
use editor_api::{Commands, WorldView};
use engine_api::ecs::{ChildOf, Entity};
use engine_api::{
    Batch, Command, DespawnAll, Duplicate, RemoveComponent, SetComponent, Spawn, SpawnThen,
};
use glam::{Affine3A, Vec3};
use scene_types::{GlobalTransform, Name, Transform};
use std::collections::HashSet;

/// Adds an empty object.
///
/// # Arguments
///
/// * `commands` - What makes the change.
/// * `name` - Its name.
/// * `parent` - The parent. `None` for the root of the scene.
pub fn add_entity(commands: &mut Commands, name: String, parent: Option<Entity>) {
    let mut spawn = Spawn::default()
        .with(&Name(name))
        .with(&Transform::default());
    if let Some(parent) = parent {
        spawn = spawn.with(&ChildOf(parent));
    }
    commands.run(tr("New object"), spawn);
}

/// Removes objects, with everything below them.
///
/// # Arguments
///
/// * `commands` - What makes the change.
/// * `entities` - The entities.
pub fn delete(commands: &mut Commands, entities: &[Entity]) {
    commands.run(tr("Delete"), DespawnAll(entities.to_vec()));
}

/// Copies objects, with everything below them.
///
/// # Arguments
///
/// * `commands` - What makes the change.
/// * `entities` - The entities.
pub fn duplicate(commands: &mut Commands, entities: &[Entity]) {
    commands.run(tr("Duplicate"), Duplicate(entities.to_vec()));
}

/// Puts entities below a new one, in the middle of them. They stay at the same place. The new one is turned and stretched
/// as its parent is: undoing that could skew it, which no [`Transform`] can say.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `commands` - What makes the change.
/// * `entities` - The entities.
pub fn group(world: WorldView, commands: &mut Commands, entities: &[Entity]) {
    let tops = without_children(world, entities);
    let places = tops
        .iter()
        .filter_map(|it| world.get::<GlobalTransform>(*it));
    let places: Vec<_> = places.map(|place| place.position()).collect();
    let center = places.iter().sum::<Vec3>() / places.len().max(1) as f32;
    let parent = shared_parent(world, &tops);
    let mut spawn = Spawn::default().with(&Name(tr("Group").to_owned()));
    if let Some(parent) = parent {
        spawn = spawn.with(&ChildOf(parent));
    }
    let parent_place = place_of(world, parent);
    let transform = Transform::at(parent_place.inverse().transform_point3(center));
    let transform = match transform.translation.is_finite() {
        true => transform,
        false => Transform::default(),
    };
    let place = parent_place * transform.affine();
    let transforms = tops.iter().map(|entity| {
        let old = world.get::<GlobalTransform>(*entity)?.affine;
        local(place, old)
    });
    let members: Vec<_> = tops.iter().copied().zip(transforms).collect();
    let command = SpawnThen {
        spawn: spawn.with(&transform),
        then: Box::new(move |group| {
            let changes = members.into_iter();
            Batch(
                changes
                    .flat_map(|(it, place)| put_under(it, Some(group), place))
                    .collect(),
            )
        }),
    };
    commands.run(tr("Make a group"), command);
}

/// The parent of every entity, if it is the same.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entities` - The entities.
fn shared_parent(world: WorldView, entities: &[Entity]) -> Option<Entity> {
    let mut parents = entities.iter().map(|entity| parent_of(world, *entity));
    let first = parents.next()??;
    parents.all(|parent| parent == Some(first)).then_some(first)
}

/// One of the axes of the world.
#[derive(Reflect, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Axis {
    #[default]
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    /// What the user reads for it, in English.
    pub fn label(self) -> &'static str {
        match self {
            Self::X => "Align on X",
            Self::Y => "Align on Y",
            Self::Z => "Align on Z",
        }
    }
}

/// Moves entities along an axis of the world until they are level with the last one.
///
/// The parents of this last one stay there too: moving one of them would move it.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `commands` - What makes the change.
/// * `entities` - The entities. The last one stays where it is.
/// * `axis` - The axis.
pub fn align(world: WorldView, commands: &mut Commands, entities: &[Entity], axis: Axis) {
    let Some(main) = entities.last().copied() else {
        return;
    };
    let Some(target) = world.get::<GlobalTransform>(main) else {
        return;
    };
    let target = target.position()[axis as usize];
    let is_fixed =
        |entity: &Entity| *entity == main || ancestors(world, main).any(|it| it == *entity);
    let mut moved = entities.to_vec();
    moved.retain(|entity| !is_fixed(entity));
    let moved = without_children(world, &moved).into_iter();
    let changes = moved.filter_map(|entity| {
        let mut position = world.get::<GlobalTransform>(entity)?.position();
        position[axis as usize] = target;
        let to_parent = place_of(world, parent_of(world, entity)).inverse();
        let transform = Transform {
            translation: to_parent.transform_point3(position),
            ..*world.get::<Transform>(entity)?
        };
        let is_valid = transform.translation.is_finite();
        is_valid.then(|| SetComponent::new(entity, &transform))
    });
    run_all(commands, tr(axis.label()), changes);
}

/// Puts entities below another one, or at the root. They stay at the same place.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `commands` - What makes the change.
/// * `entities` - The entities.
/// * `parent` - The parent. `None` for the root of the scene.
pub fn move_to(
    world: WorldView,
    commands: &mut Commands,
    entities: &[Entity],
    parent: Option<Entity>,
) {
    let moved = without_children(world, entities).into_iter();
    let moved =
        moved.filter(|entity| Some(*entity) != parent && parent_of(world, *entity) != parent);
    let changes = moved.map(|entity| {
        let place = world.get::<GlobalTransform>(entity);
        let transform = place.and_then(|place| local(place_of(world, parent), place.affine));
        Batch(put_under(entity, parent, transform))
    });
    run_all(commands, tr("Move in the hierarchy"), changes);
}

/// Changes the parent of an entity, and its place if there is a new one.
///
/// # Arguments
///
/// * `entity` - The entity.
/// * `parent` - The parent. `None` for the root of the scene.
/// * `transform` - Its new place, from its parent. `None` to keep the numbers that it has.
fn put_under(
    entity: Entity,
    parent: Option<Entity>,
    transform: Option<Transform>,
) -> Vec<Box<dyn Command>> {
    let mut changes: Vec<Box<dyn Command>> = vec![match parent {
        Some(parent) => Box::new(SetComponent::new(entity, &ChildOf(parent))),
        None => Box::new(RemoveComponent::new::<ChildOf>(entity)),
    }];
    if let Some(transform) = transform {
        changes.push(Box::new(SetComponent::new(entity, &transform)));
    }
    changes
}

/// Makes several changes that the user sees as one.
///
/// # Arguments
///
/// * `commands` - What makes the change.
/// * `label` - What the user reads for all of them, in their language.
/// * `changes` - The changes.
fn run_all<C: Command + 'static>(
    commands: &mut Commands,
    label: &str,
    changes: impl Iterator<Item = C>,
) {
    let changes = Batch::of(changes);
    if !changes.0.is_empty() {
        commands.run(label, changes);
    }
}

/// Leaves out the entities that go along with another one, being below it.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entities` - The entities.
fn without_children(world: WorldView, entities: &[Entity]) -> Vec<Entity> {
    let all: HashSet<_> = entities.iter().copied().collect();
    let is_below = |entity: &Entity| ancestors(world, *entity).any(|it| all.contains(&it));
    let tops = entities.iter().filter(|entity| !is_below(entity));
    tops.copied().collect()
}

/// Where an entity is, or the origin of the world without one.
///
/// # Arguments
///
/// * `world` - The scene.
/// * `entity` - The entity.
fn place_of(world: WorldView, entity: Option<Entity>) -> Affine3A {
    let place = entity.and_then(|entity| world.get::<GlobalTransform>(entity));
    place.map(|place| place.affine).unwrap_or_default()
}

/// What puts an entity at `place` below a parent. `None` if this parent is flat.
///
/// # Arguments
///
/// * `parent` - The place of the parent.
/// * `place` - The place of the entity, in the world.
fn local(parent: Affine3A, place: Affine3A) -> Option<Transform> {
    Transform::from_affine(&(parent.inverse() * place))
}
