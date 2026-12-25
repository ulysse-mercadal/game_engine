mod common;

use bevy_reflect::Reflect;
use common::{Name, Position};
use ecs::{
    Access, ChildOf, Component, ComponentDescriptor, EcsError, Entity, FnSystem, Host, Lifecycle,
    MigrationError, Phase, Relation, Schedule, Value, World,
};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Component, Reflect, Default)]
#[component(id = "test.aims_at", relation = "detach")]
struct AimsAt {
    target: Entity,
    accuracy: f32,
}

fn aim(target: Entity) -> AimsAt {
    AimsAt {
        target,
        accuracy: 0.5,
    }
}

fn spawn_child(world: &mut World, parent: Entity) -> Entity {
    world.spawn(ChildOf(parent)).unwrap()
}

#[test]
fn children_follow_every_change_of_parent() {
    let mut world = World::new();
    let [a, b] = [(); 2].map(|()| world.spawn(()).unwrap());
    let children = [(); 3].map(|()| spawn_child(&mut world, a));
    assert_eq!(world.sources::<ChildOf>(a), children);

    world.insert(children[0], ChildOf(b)).unwrap();
    // The same parent again changes nothing.
    world.insert(children[1], ChildOf(a)).unwrap();
    assert_eq!(world.sources::<ChildOf>(a), &children[1..]);
    assert_eq!(world.sources::<ChildOf>(b), [children[0]]);

    world.remove::<ChildOf>(children[1]);
    world.despawn(children[2]);
    assert!(world.sources::<ChildOf>(a).is_empty());
    assert!(world.is_alive(children[1]));
    assert_eq!(world.get::<ChildOf>(children[0]).unwrap().target(), b);
}

#[test]
fn a_whole_tree_dies_from_the_leaves() {
    let mut world = World::new();
    let died = Arc::new(Mutex::new(Vec::new()));
    let log = died.clone();
    let observe = world.observe::<Position>(Lifecycle::Removed, move |world, entity, _| {
        let parent = world.get::<ChildOf>(entity).map(|parent| parent.target());
        assert!(parent.is_none_or(|parent| world.is_alive(parent)));
        log.lock().unwrap().push(entity);
    });
    observe.unwrap();
    let root = world.spawn(Position(0.0)).unwrap();
    let child = world.spawn((Position(0.0), ChildOf(root))).unwrap();
    let leaf = world.spawn((Position(0.0), ChildOf(child))).unwrap();
    let other = world.spawn(Position(0.0)).unwrap();

    assert!(world.despawn(root));
    assert_eq!(*died.lock().unwrap(), [leaf, child, root]);
    assert_eq!(world.entities().collect::<Vec<_>>(), [other]);
    assert!(world.take_failures().is_empty());
}

#[test]
fn deep_trees_are_built_and_removed_quickly() {
    let count = if cfg!(miri) { 50 } else { 100_000 };
    let mut world = World::new();
    let root = world.spawn(()).unwrap();
    let mut last = root;
    for _ in 0..count {
        last = spawn_child(&mut world, last);
    }
    rebuild::<ChildOf>(&mut world);
    assert_eq!(world.entity_count(), count + 1);
    world.despawn(root);
    assert_eq!(world.entity_count(), 0);

    last = world.spawn(()).unwrap();
    for _ in 0..count {
        let parent = world.spawn(()).unwrap();
        world.insert(last, ChildOf(parent)).unwrap();
        last = parent;
    }
    world.despawn(last);
    assert_eq!(world.entity_count(), 0);
}

#[test]
fn losing_a_target_only_removes_the_link() {
    let mut world = World::new();
    let removed = Arc::new(Mutex::new(Vec::new()));
    let log = removed.clone();
    let observe = world.observe::<AimsAt>(Lifecycle::Removed, move |world, entity, _| {
        let accuracy = world.get::<AimsAt>(entity).unwrap().accuracy;
        log.lock().unwrap().push((entity, accuracy));
    });
    observe.unwrap();
    let target = world.spawn(()).unwrap();
    let turret = world.spawn((Position(1.0), aim(target))).unwrap();

    world.despawn(target);
    assert!(world.is_alive(turret));
    assert!(!world.has::<AimsAt>(turret));
    assert!(world.has::<Position>(turret));
    assert_eq!(*removed.lock().unwrap(), [(turret, 0.5)]);
}

#[test]
fn a_parent_cannot_become_its_own_descendant() {
    let mut world = World::new();
    let root = world.spawn(()).unwrap();
    let child = spawn_child(&mut world, root);
    let leaf = spawn_child(&mut world, child);

    let cycle = |source_entity, target| {
        Err(EcsError::RelationCycle {
            source_entity,
            target,
        })
    };
    assert_eq!(world.insert(root, ChildOf(leaf)), cycle(root, leaf));
    assert_eq!(world.insert(root, ChildOf(root)), cycle(root, root));
    assert!(!world.has::<ChildOf>(root));
    assert_eq!(world.sources::<ChildOf>(leaf), []);

    // Entities may aim at each other.
    world.insert(root, aim(child)).unwrap();
    world.insert(child, aim(root)).unwrap();
    world.despawn(root);
    assert_eq!(world.entity_count(), 0);
}

#[derive(Component, Reflect, Default)]
#[component(id = "test.owned_by", relation = "despawn")]
struct OwnedBy(Entity);

#[test]
fn dependents_die_before_all_they_depend_on() {
    let mut world = World::new();
    let died = Arc::new(Mutex::new(Vec::new()));
    let log = died.clone();
    let observe = world.observe::<ChildOf>(Lifecycle::Removed, move |world, entity, _| {
        log.lock()
            .unwrap()
            .push((entity, world.has::<OwnedBy>(entity)));
    });
    observe.unwrap();
    let root = world.spawn(()).unwrap();
    let middle = world.spawn(OwnedBy(root)).unwrap();
    let leaf = world.spawn((ChildOf(root), OwnedBy(middle))).unwrap();
    world.despawn(root);
    assert_eq!(*died.lock().unwrap(), [(leaf, true)]);
    assert_eq!(world.entity_count(), 0);
}

#[test]
fn dependencies_through_two_relations_can_loop() {
    let mut world = World::new();
    let a = world.spawn(()).unwrap();
    let b = spawn_child(&mut world, a);
    world.insert(a, OwnedBy(b)).unwrap();
    assert!(world.despawn(a));
    assert_eq!(world.entity_count(), 0);
}

#[test]
fn a_dead_target_is_refused() {
    let mut world = World::new();
    let dead = world.spawn(()).unwrap();
    world.despawn(dead);
    let entity = world.spawn(()).unwrap();
    assert_eq!(
        world.insert(entity, ChildOf(dead)),
        Err(EcsError::DeadTarget(dead))
    );
    let nothing = Entity::default();
    assert_eq!(
        world.insert(entity, ChildOf::default()),
        Err(EcsError::DeadTarget(nothing))
    );
    assert!(world.spawn((Position(0.0), ChildOf(dead))).is_err());
    assert_eq!(world.entity_count(), 1);
}

#[test]
fn a_target_that_dies_first_cancels_deferred_changes() {
    let mut world = World::new();
    let parent = world.spawn(()).unwrap();
    let entity = world.spawn(()).unwrap();
    let mut deferred = world.deferred();
    deferred.despawn(parent);
    deferred.spawn((Position(0.0), ChildOf(parent)));
    deferred.insert(entity, (Position(0.0), ChildOf(parent), Name::default()));
    world.flush();
    assert!(world.take_failures().is_empty());
    assert_eq!(world.entities().collect::<Vec<_>>(), [entity]);
    assert!(!world.has::<Position>(entity));
}

#[test]
fn deferred_changes_that_close_a_cycle_are_dropped() {
    let mut world = World::new();
    let [a, b] = [(); 2].map(|()| world.spawn(()).unwrap());
    let mut deferred = world.deferred();
    deferred.insert(a, ChildOf(b));
    deferred.insert(b, ChildOf(a));
    world.flush();
    assert!(world.take_failures().is_empty());
    assert_eq!(world.sources::<ChildOf>(b), [a]);
    assert!(!world.has::<ChildOf>(b));
}

#[test]
fn a_new_entity_can_have_children_right_away() {
    let mut world = World::new();
    let mut deferred = world.deferred();
    let parent = deferred.spawn(());
    let child = deferred.spawn(ChildOf(parent));
    world.flush();
    assert_eq!(world.sources::<ChildOf>(parent), [child]);
}

#[test]
fn systems_read_links_they_declared() {
    let mut world = World::new();
    let parent = world.spawn(()).unwrap();
    let child = spawn_child(&mut world, parent);
    let found = Arc::new(Mutex::new(Vec::<Entity>::new()));
    let output = found.clone();
    let mut schedule = Schedule::default();
    let access = Access::new().query::<&ChildOf>();
    let declared = FnSystem::new("declared", access, move |ctx| {
        output
            .lock()
            .unwrap()
            .extend(ctx.sources::<ChildOf>(parent));
    });
    let undeclared = FnSystem::new("undeclared", Access::new(), move |ctx| {
        ctx.sources::<ChildOf>(parent);
    });
    schedule.add(Phase::Update, declared).unwrap();
    schedule.add(Phase::Update, undeclared).unwrap();
    schedule.run(&mut world, Duration::ZERO);
    assert_eq!(*found.lock().unwrap(), [child]);
    assert_eq!(schedule.take_failures().len(), 1);
}

fn rebuild<T: Component>(world: &mut World) {
    let descriptor = ComponentDescriptor::of::<T>();
    let prepared = world.prepare_components(&[descriptor]).unwrap();
    world.commit_components(prepared);
}

#[test]
fn links_survive_a_rebuilt_storage() {
    let mut world = World::new();
    let parent = world.spawn(()).unwrap();
    let children = [(); 4].map(|()| spawn_child(&mut world, parent));
    // The storage is no longer in the order of the links.
    world.despawn(children[0]);
    world.set_enabled::<ChildOf>(children[2], false);

    rebuild::<ChildOf>(&mut world);
    assert_eq!(world.sources::<ChildOf>(parent), &children[1..]);
    world.despawn(parent);
    assert_eq!(world.entity_count(), 0);
}

#[test]
fn migration_to_an_impossible_target_removes_the_link() {
    /// Every target becomes the first entity.
    #[derive(Component, Reflect, Default)]
    #[component(id = "engine.child_of", version = 2, migrate = to_first, relation = "despawn")]
    struct ChildOfFirst(Entity);

    fn to_first(_: u32, _: Value) -> Result<Value, MigrationError> {
        Ok(serde_json::to_value(Entity::new(0, 0)).unwrap())
    }

    let mut world = World::new();
    let [first, second] = [(); 2].map(|()| world.spawn(Name::default()).unwrap());
    world.insert(first, ChildOf(second)).unwrap();
    let other = spawn_child(&mut world, second);

    rebuild::<ChildOfFirst>(&mut world);
    assert!(!world.has::<ChildOfFirst>(first));
    assert_eq!(world.sources::<ChildOfFirst>(first), [other]);
}

#[test]
fn migration_that_creates_cycles_cuts_each_one_once() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "engine.child_of", version = 2, migrate = to_next, relation = "despawn")]
    struct ChildOfNext(Entity);

    /// Moves targets 4 places back: 0 and 1 then point to each other, like 2 and 3.
    fn to_next(_: u32, old: Value) -> Result<Value, MigrationError> {
        let old: Entity = serde_json::from_value(old).unwrap();
        let next = Entity::new(old.index() - 4, 0);
        Ok(serde_json::to_value(next).unwrap())
    }

    let mut world = World::new();
    let entities: Vec<_> = (0..8).map(|_| world.spawn(()).unwrap()).collect();
    for (source, target) in [(0, 1), (1, 0), (2, 3), (3, 2)] {
        let target = ChildOf(entities[target + 4]);
        world.insert(entities[source], target).unwrap();
    }
    rebuild::<ChildOfNext>(&mut world);
    assert_eq!(world.query::<&ChildOfNext>().iter().count(), 2);
}

/// Parent of each entity that is alive.
type Model = BTreeMap<Entity, Option<Entity>>;

fn ancestors(model: &Model, entity: Entity) -> impl Iterator<Item = Entity> {
    std::iter::successors(Some(entity), |entity| model[entity])
}

#[test]
fn links_agree_with_a_simple_model_after_random_edits() {
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut below = move |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % limit as u64) as usize
    };
    let mut world = World::new();
    world.group::<(ChildOf, Position)>().unwrap();
    let mut model = Model::new();
    for step in 0..if cfg!(miri) { 80 } else { 2000 } {
        if model.len() < 2 || below(4) == 0 {
            model.insert(world.spawn(Position(0.0)).unwrap(), None);
            continue;
        }
        let entities: Vec<_> = model.keys().copied().collect();
        let entity = entities[below(entities.len())];
        match below(12) {
            0 => {
                world.despawn(entity);
                let doomed = |other: &Entity| ancestors(&model, *other).any(|e| e == entity);
                let doomed: Vec<_> = entities.iter().copied().filter(doomed).collect();
                model.retain(|other, _| !doomed.contains(other));
            }
            1 | 2 => {
                world.remove::<ChildOf>(entity);
                model.insert(entity, None);
            }
            3 => {
                world.set_enabled::<ChildOf>(entity, step % 2 == 0);
            }
            4 => rebuild::<ChildOf>(&mut world),
            _ => {
                let parent = entities[below(entities.len())];
                let is_valid = ancestors(&model, parent).all(|other| other != entity);
                assert_eq!(world.insert(entity, ChildOf(parent)).is_ok(), is_valid);
                if is_valid {
                    model.insert(entity, Some(parent));
                }
            }
        }
        assert_eq!(world.entity_count(), model.len());
        for entity in model.keys() {
            let mut children = world.sources::<ChildOf>(*entity).to_vec();
            children.sort();
            let expected = model.iter().filter(|(_, parent)| **parent == Some(*entity));
            assert_eq!(
                children,
                expected.map(|(child, _)| *child).collect::<Vec<_>>()
            );
        }
    }
}
