//! Keeps the entities of a model like its file, without losing what was changed since.

use crate::digest::digest;
use crate::objects::{Content, Object};
use engine_api::ecs::{ChildOf, Component, Entity, World};
use import_types::{Model, ModelPart, ModelSpawned};
use light_types::{DirectionalLight, PointLight};
use scene_types::{Camera, MeshInstance, Name, Transform};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

/// Creates, changes and removes the entities under `root` so that they follow `content`.
pub fn follow_file(world: &mut World, root: Entity, path: String, content: &Content) {
    if !world.is_alive(root) {
        return;
    }
    // Queries do not see it when it is disabled, but the children are there.
    if world.is_enabled::<ModelSpawned>(root) == Some(false) {
        world.set_enabled::<ModelSpawned>(root, true);
        return;
    }
    if !world.has::<Transform>(root) {
        insert(world, root, Transform::default());
    }
    let spawned = world.get::<ModelSpawned>(root).map(|it| it.clone());
    let parts = match &spawned {
        Some(_) => parts_under(world, root),
        None => Vec::new(),
    };
    let spawned = spawned.unwrap_or_default();
    follow_objects(world, &parts, content);
    let mut children = add_objects(world, root, &parts, &spawned.keys, content);
    remove_objects(world, &parts, content);
    let old = spawned.children.into_iter();
    children.extend(old.filter(|child| world.is_alive(*child)));
    let keys = content.objects.iter();
    let spawned = ModelSpawned {
        path,
        children,
        digest: content.digest,
        keys: keys.map(|object| object.part.key.clone()).collect(),
    };
    insert(world, root, spawned);
}

/// Entities that come from the file of `root`, parents first. Not those of a model inside.
fn parts_under(world: &World, root: Entity) -> Vec<(Entity, ModelPart)> {
    let mut found = Vec::new();
    let mut to_visit = vec![root];
    while let Some(parent) = to_visit.pop() {
        for child in world.sources::<ChildOf>(parent).iter().copied() {
            if let Some(part) = world.get::<ModelPart>(child) {
                found.push((child, part.clone()));
            }
            if !world.has::<Model>(child) {
                to_visit.push(child);
            }
        }
    }
    found
}

/// Changes those that the file still has.
fn follow_objects(world: &mut World, parts: &[(Entity, ModelPart)], content: &Content) {
    let objects = content.objects.iter();
    let objects: BTreeMap<_, _> = objects.map(|it| (&it.part.key, it)).collect();
    for (entity, part) in parts {
        let Some(object) = objects.get(&part.key) else {
            continue;
        };
        if object.part != *part {
            follow_object(world, *entity, part, object);
        }
    }
}

fn follow_object(world: &mut World, entity: Entity, part: &ModelPart, object: &Object) {
    follow(world, entity, part, Some(&object.name));
    follow(world, entity, part, Some(&object.transform));
    follow::<MeshInstance>(world, entity, part, object.mesh.as_ref());
    follow::<Camera>(world, entity, part, object.camera.as_ref());
    follow::<PointLight>(world, entity, part, object.point_light.as_ref());
    follow::<DirectionalLight>(world, entity, part, object.sun.as_ref());
    insert(world, entity, object.part.clone());
}

/// Gives the component of the file to an entity, if the file has a new one and if the entity
/// still has the former one.
fn follow<C: Component + Clone + Debug>(
    world: &mut World,
    entity: Entity,
    part: &ModelPart,
    new: Option<&C>,
) {
    if new.map(digest) == given::<C>(part) || !has_given::<C>(world, entity, part) {
        return;
    }
    match new {
        // It stays disabled if it is.
        Some(new) => insert(world, entity, new.clone()),
        None => _ = world.remove::<C>(entity),
    }
}

fn given<C: Component>(part: &ModelPart) -> Option<u64> {
    let given = part.given.iter().find(|given| given.id == C::ID);
    given.map(|given| given.digest)
}

/// Creates those that are new in the file. Returns the new children of `root`.
fn add_objects(
    world: &mut World,
    root: Entity,
    parts: &[(Entity, ModelPart)],
    known: &[String],
    content: &Content,
) -> Vec<Entity> {
    let known: BTreeSet<_> = known.iter().collect();
    // The first of its copies is the original.
    let parts = parts.iter().rev();
    let mut entities: BTreeMap<_, _> = parts.map(|(entity, part)| (&part.key, *entity)).collect();
    let mut children = Vec::new();
    for object in &content.objects {
        let key = &object.part.key;
        // It is already there, or was deleted.
        if known.contains(key) {
            continue;
        }
        let parent = match object.parent {
            Some(parent) => entities.get(&content.objects[parent].part.key).copied(),
            None => Some(root),
        };
        // Neither is what belongs to something deleted.
        let Some(parent) = parent else {
            continue;
        };
        let entity = spawn(world, object, parent);
        entities.insert(key, entity);
        if parent == root {
            children.push(entity);
        }
    }
    children
}

fn spawn(world: &mut World, object: &Object, parent: Entity) -> Entity {
    let base = (object.name.clone(), object.transform, object.part.clone());
    let entity = world.spawn(base).expect("each component is there once");
    insert(world, entity, ChildOf(parent));
    insert_some(world, entity, object.mesh.as_ref());
    insert_some(world, entity, object.camera.as_ref());
    insert_some(world, entity, object.point_light.as_ref());
    insert_some(world, entity, object.sun.as_ref());
    entity
}

/// Removes those that the file does not have anymore. One that was changed, or that contains
/// something else, stays and does not follow the file anymore.
fn remove_objects(world: &mut World, parts: &[(Entity, ModelPart)], content: &Content) {
    let objects = content.objects.iter();
    let keys: BTreeSet<_> = objects.map(|object| &object.part.key).collect();
    // What they contain goes first.
    for (entity, part) in parts.iter().rev() {
        if keys.contains(&part.key) {
            continue;
        }
        if world.dependents(*entity).is_empty() && is_as_given(world, *entity, part) {
            world.despawn(*entity);
        } else {
            world.remove::<ModelPart>(*entity);
        }
    }
}

fn is_as_given(world: &World, entity: Entity, part: &ModelPart) -> bool {
    let given = part.given.iter().map(|given| given.id.as_str());
    let known: BTreeSet<_> = given.chain([ChildOf::ID, ModelPart::ID]).collect();
    let ids = world.lasting_ids(entity);
    ids.iter().all(|id| known.contains(id))
        && has_given::<Name>(world, entity, part)
        && has_given::<Transform>(world, entity, part)
        && has_given::<MeshInstance>(world, entity, part)
        && has_given::<Camera>(world, entity, part)
        && has_given::<PointLight>(world, entity, part)
        && has_given::<DirectionalLight>(world, entity, part)
}

fn has_given<C: Component + Debug>(world: &World, entity: Entity, part: &ModelPart) -> bool {
    let current = world.get::<C>(entity);
    current.map(|component| digest(&*component)) == given::<C>(part)
}

fn insert_some<C: Component + Clone>(world: &mut World, entity: Entity, value: Option<&C>) {
    if let Some(value) = value {
        insert(world, entity, value.clone());
    }
}

fn insert<C: Component>(world: &mut World, entity: Entity, component: C) {
    let result = world.insert(entity, component);
    result.expect("the entity is alive");
}
