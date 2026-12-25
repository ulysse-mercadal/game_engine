//! Keeps the entities of a model like its file, without losing what was changed since.

use crate::digest::digest;
use crate::objects::{Content, Object, give};
use engine_api::ecs::{ChildOf, Component, Entity, World};
use import_types::{GivenComponent, ModelPart, ModelSpawned};
use light_types::{DirectionalLight, PointLight};
use scene_types::{Camera, MeshInstance, Name, Transform};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;

type Parts = Vec<(Entity, ModelPart)>;

/// Removes what was created for a model, except the children that the user moved somewhere
/// else.
pub fn empty_model(world: &mut World, model: Entity) {
    let Some(spawned) = world.remove::<ModelSpawned>(model) else {
        return;
    };
    for child in spawned.children {
        let parent = world.get::<ChildOf>(child).map(|link| link.0);
        if parent == Some(model) {
            world.despawn(child);
        }
    }
    for (entity, _) in find_parts(world, model) {
        world.remove::<ModelPart>(entity);
    }
}

/// Creates, changes and removes the entities of a model so that they follow its file.
pub fn fill_model(world: &mut World, model: Entity, path: String, content: &Content) {
    // Queries do not see it when it is disabled, but the children are there.
    if world.is_enabled::<ModelSpawned>(model) == Some(false) {
        world.set_enabled::<ModelSpawned>(model, true);
        return;
    }
    if !world.is_alive(model) {
        return;
    }
    if !world.has::<Transform>(model) {
        insert(world, model, Transform::default());
    }
    let spawned = world.get::<ModelSpawned>(model).map(|it| it.clone());
    let mut spawned = spawned.unwrap_or_default();
    spawned.path = path;
    spawned.digest = content.digest;
    let parts = find_parts(world, model);
    update_objects(world, &parts, content);
    add_objects(world, model, &parts, &mut spawned, content);
    remove_objects(world, &parts, content);
    let children = &mut spawned.children;
    children.retain(|child| world.has::<ModelPart>(*child));
    insert(world, model, spawned);
}

/// Entities that come from the file of a model, parents first and older ones first. Those
/// that were moved out of the model are not there.
fn find_parts(world: &World, model: Entity) -> Parts {
    let mut found = Vec::new();
    let mut to_visit = vec![model];
    while let Some(entity) = to_visit.pop() {
        let part = world.get::<ModelPart>(entity);
        if let Some(part) = part.filter(|part| part.model == model) {
            found.push((entity, part.clone()));
        }
        let children = world.sources::<ChildOf>(entity);
        to_visit.extend(children.iter().rev());
    }
    found
}

/// Changes the entities whose object is still in the file.
fn update_objects(world: &mut World, parts: &Parts, content: &Content) {
    let objects = content.objects.iter();
    let objects: BTreeMap<_, _> = objects.map(|object| (&object.key, object)).collect();
    for (entity, part) in parts {
        let object = objects.get(&part.key);
        if let Some(object) = object.filter(|object| object.given != part.given) {
            update_components(world, *entity, part, object);
        }
    }
}

fn update_components(world: &mut World, entity: Entity, part: &ModelPart, object: &Object) {
    let given = [
        update(world, entity, part, Some(&object.name)),
        update(world, entity, part, Some(&object.transform)),
        update(world, entity, part, object.mesh.as_ref()),
        update(world, entity, part, object.camera.as_ref()),
        update(world, entity, part, object.point_light.as_ref()),
        update(world, entity, part, object.sun.as_ref()),
    ];
    let given = given.into_iter().flatten().collect();
    let part = part.clone();
    insert(world, entity, ModelPart { given, ..part });
}

/// Gives the component of the file to an entity, unless the one it has was changed by the
/// user. Returns what the entity got from the file.
fn update<C: Component + Clone + Debug>(
    world: &mut World,
    entity: Entity,
    part: &ModelPart,
    new: Option<&C>,
) -> Option<GivenComponent> {
    let former = given::<C>(part).cloned();
    let current = world.get::<C>(entity).map(|component| give(&*component));
    let given = new.map(give);
    if current != given {
        if current != former {
            return former;
        }
        match new {
            // It stays disabled if it is.
            Some(new) => insert(world, entity, new.clone()),
            None => _ = world.remove::<C>(entity),
        }
    }
    given
}

fn given<C: Component>(part: &ModelPart) -> Option<&GivenComponent> {
    part.given.iter().find(|given| given.id == C::ID)
}

/// Creates the entities of the objects that are new in the file.
fn add_objects(
    world: &mut World,
    model: Entity,
    parts: &Parts,
    spawned: &mut ModelSpawned,
    content: &Content,
) {
    let known: BTreeSet<_> = spawned.keys.drain(..).collect();
    // When some are copies of others, the oldest one is kept.
    let parts = parts.iter().rev();
    let mut entities: BTreeMap<_, _> = parts.map(|(entity, part)| (&part.key, *entity)).collect();
    for object in &content.objects {
        let key = &object.key;
        if known.contains(key) {
            spawned.keys.push(key.clone());
            continue;
        }
        let parent = match object.parent {
            Some(parent) => entities.get(&content.objects[parent].key).copied(),
            None => Some(model),
        };
        // The user deleted its parent.
        let Some(parent) = parent else {
            continue;
        };
        let entity = spawn(world, object, model, parent);
        entities.insert(key, entity);
        spawned.keys.push(key.clone());
        if parent == model {
            spawned.children.push(entity);
        }
    }
}

fn spawn(world: &mut World, object: &Object, model: Entity, parent: Entity) -> Entity {
    let part = ModelPart {
        model,
        parent,
        key: object.key.clone(),
        given: object.given.clone(),
    };
    let base = (object.name.clone(), object.transform, part, ChildOf(parent));
    let entity = world.spawn(base).expect("each component is there once");
    insert_some(world, entity, object.mesh.as_ref());
    insert_some(world, entity, object.camera.as_ref());
    insert_some(world, entity, object.point_light.as_ref());
    insert_some(world, entity, object.sun.as_ref());
    entity
}

/// Removes the entities whose object is not in the file anymore. One that was copied, changed,
/// or that contains something else stays, and does not follow the file anymore.
fn remove_objects(world: &mut World, parts: &Parts, content: &Content) {
    let objects = content.objects.iter();
    let keys: BTreeSet<_> = objects.map(|object| &object.key).collect();
    let mut seen = BTreeSet::new();
    let gone = parts.iter().filter(|(_, part)| !keys.contains(&part.key));
    let gone: Vec<_> = gone
        .map(|(entity, part)| (*entity, part, !seen.insert(&part.key)))
        .collect();
    // What they contain goes first.
    for (entity, part, is_copy) in gone.into_iter().rev() {
        let is_free = !is_copy && world.dependents(entity).is_empty();
        if is_free && is_as_given(world, entity, part) {
            world.despawn(entity);
        } else {
            world.remove::<ModelPart>(entity);
        }
    }
}

/// Whether the user changed nothing, not even its place.
fn is_as_given(world: &World, entity: Entity, part: &ModelPart) -> bool {
    let given = part.given.iter().map(|given| given.id.as_str());
    let known: BTreeSet<_> = given.chain([ChildOf::ID, ModelPart::ID]).collect();
    let is_usual =
        |id: &&str| known.contains(id) && world.is_enabled_by_id(entity, id) == Some(true);
    let parent = world.get::<ChildOf>(entity).map(|link| link.0);
    parent == Some(part.parent)
        && world.lasting_ids(entity).iter().all(is_usual)
        && has_given::<Name>(world, entity, part)
        && has_given::<Transform>(world, entity, part)
        && has_given::<MeshInstance>(world, entity, part)
        && has_given::<Camera>(world, entity, part)
        && has_given::<PointLight>(world, entity, part)
        && has_given::<DirectionalLight>(world, entity, part)
}

fn has_given<C: Component + Debug>(world: &World, entity: Entity, part: &ModelPart) -> bool {
    let current = world.get::<C>(entity);
    current.map(|component| digest(&*component)) == given::<C>(part).map(|given| given.digest)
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
