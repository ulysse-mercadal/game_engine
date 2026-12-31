mod common;

use bevy_reflect::Reflect;
use common::{Name, Position};
use ecs::{ChildOf, Component, EcsError, Entity, Prefab, PrefabInstance, World};

#[derive(Component, Reflect, Default, Clone, Copy, PartialEq, Debug)]
#[component(id = "test.follows")]
struct Follows(Entity);

/// Parent of an entity.
///
/// # Arguments
///
/// * `world` - Its world.
/// * `entity` - The entity.
fn parent(world: &World, entity: Entity) -> Option<Entity> {
    world.get::<ChildOf>(entity).map(|link| link.0)
}

#[test]
fn a_copy_has_its_own_children() {
    let mut world = World::new();
    let root = world.spawn(()).unwrap();
    let top = world.spawn((Position(1.0), ChildOf(root))).unwrap();
    let child = world.spawn((Name("child".into()), ChildOf(top))).unwrap();
    world.insert(top, Follows(child)).unwrap();
    world.set_enabled::<Position>(top, false);

    let copy = world.copy(&[top]).unwrap()[0];
    assert_eq!(parent(&world, copy), Some(root));
    assert_eq!(world.is_enabled::<Position>(copy), Some(false));
    let children = world.sources::<ChildOf>(copy);
    assert_eq!(children.len(), 1);
    assert_ne!(children[0], child);
    assert_eq!(world.get::<Name>(children[0]).unwrap().0, "child");
    assert_eq!(world.get::<Follows>(copy).unwrap().0, children[0]);
    assert_eq!(world.sources::<ChildOf>(top), [child]);
}

#[test]
fn entities_copied_together_follow_each_other() {
    let mut world = World::new();
    let leader = world.spawn(Position(0.0)).unwrap();
    let outside = world.spawn(Position(0.0)).unwrap();
    let first = world.spawn(Follows(leader)).unwrap();
    let second = world.spawn(Follows(outside)).unwrap();
    let copies = world.copy(&[first, leader, second]).unwrap();
    assert_eq!(world.get::<Follows>(copies[0]).unwrap().0, copies[1]);
    assert_eq!(world.get::<Follows>(copies[2]).unwrap().0, outside);
}

#[test]
fn what_was_copied_can_be_pasted_once_it_is_gone() {
    let mut world = World::new();
    let root = world.spawn(()).unwrap();
    let top = world.spawn((Position(1.0), ChildOf(root))).unwrap();
    world.spawn((Name("child".into()), ChildOf(top))).unwrap();
    let copied = world.take_copy(&[top]).unwrap();
    world.insert(top, Position(2.0)).unwrap();
    world.despawn(root);
    for _ in 0..2 {
        let new = world.paste(&copied).unwrap()[&top];
        assert_eq!(world.get::<Position>(new).unwrap().0, 1.0);
        assert_eq!(parent(&world, new), None);
        let children = world.sources::<ChildOf>(new);
        assert_eq!(world.get::<Name>(children[0]).unwrap().0, "child");
    }
    assert_eq!(world.entity_count(), 4);
}

#[test]
fn an_entity_is_copied_once() {
    let mut world = World::new();
    let top = world.spawn(()).unwrap();
    let child = world.spawn(ChildOf(top)).unwrap();
    let copies = world.copy(&[child, top]).unwrap();
    assert_eq!(world.entity_count(), 4);
    assert_eq!(parent(&world, copies[0]), Some(copies[1]));
}

#[test]
fn a_dead_entity_cannot_be_copied() {
    let mut world = World::new();
    let alive = world.spawn(Position(0.0)).unwrap();
    let dead = world.spawn(()).unwrap();
    world.despawn(dead);
    let error = world.copy(&[alive, dead]).unwrap_err();
    assert!(matches!(error, EcsError::DeadEntity(entity) if entity == dead));
    assert_eq!(world.entity_count(), 1);
}

#[test]
fn only_the_copy_of_a_whole_instance_follows_the_prefab() {
    let mut world = World::new();
    let root = world.spawn(Position(1.0)).unwrap();
    let child = world.spawn((Position(2.0), ChildOf(root))).unwrap();
    world.save_prefab("lamp", root).unwrap();

    let whole = world.copy(&[root]).unwrap()[0];
    assert_eq!(world.get::<PrefabInstance>(whole).unwrap().root, whole);
    let part = world.copy(&[child]).unwrap()[0];
    assert!(!world.has::<PrefabInstance>(part));

    let mut prefab = world.prefab("lamp").unwrap().clone();
    let node = prefab.nodes.get_mut(&Prefab::ROOT).unwrap();
    node.components.get_mut("test.position").unwrap().value = 5.0.into();
    world.set_prefab("lamp", prefab).unwrap();
    assert_eq!(world.get::<Position>(whole).unwrap().0, 5.0);
}
