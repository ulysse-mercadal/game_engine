mod common;

use bevy_reflect::Reflect;
use common::{Name, Position};
use ecs::{ChildOf, Component, EcsError, Entity, Host, Inactive, PrefabInstance, Scene, World};

#[derive(Component, Reflect, Default, Clone, Copy, PartialEq, Debug)]
#[component(id = "test.follows")]
struct Follows(Entity);

#[derive(Component, Reflect, Default)]
#[component(id = "test.computed", transient)]
struct Computed(f32);

fn world() -> World {
    let mut world = World::new();
    world.register::<ChildOf>().unwrap();
    world.register::<Follows>().unwrap();
    world.register::<Position>().unwrap();
    world.register::<Name>().unwrap();
    world
}

/// The entity that has a name.
///
/// # Arguments
///
/// * `world` - The world.
/// * `name` - The name.
fn named(world: &World, name: &str) -> Entity {
    let names = world.query::<(Entity, &Name)>();
    names.iter().find(|(_, other)| other.0 == name).unwrap().0
}

/// Two trees, where an entity of the first follows one of the second.
fn sample() -> World {
    let mut world = world();
    let top = world.spawn(Name("top".into())).unwrap();
    let child = world.spawn((Name("child".into()), ChildOf(top))).unwrap();
    let other = world.spawn((Name("other".into()), Position(3.0))).unwrap();
    world.insert(child, Follows(other)).unwrap();
    world.set_enabled::<Position>(other, false);
    world
}

/// The entities do not get the same handles.
#[test]
fn a_scene_comes_back_through_a_file() {
    let scene = sample().save_scene().unwrap();
    let text = serde_json::to_string(&scene).unwrap();
    let read: Scene = serde_json::from_str(&text).unwrap();
    assert_eq!(read, scene);

    let mut world = world();
    world.spawn(()).unwrap();
    let entities = world.load_scene(&read).unwrap();
    assert_eq!(entities.len(), 3);
    let [top, child, other] = ["top", "child", "other"].map(|name| named(&world, name));
    assert_eq!(world.get::<ChildOf>(child).unwrap().0, top);
    assert_eq!(world.get::<Follows>(child).unwrap().0, other);
    assert_eq!(world.is_enabled::<Position>(other), Some(false));
}

#[test]
fn entities_keep_their_number() {
    let mut world = world();
    let scene = sample().save_scene().unwrap();
    world.load_scene(&scene).unwrap();
    assert_eq!(world.save_scene().unwrap(), scene);

    let top = named(&world, "top");
    world.despawn(top);
    let other = named(&world, "other");
    world.copy(&[other]).unwrap();
    let changed = world.save_scene().unwrap();
    let numbers: Vec<_> = changed.entities.keys().copied().collect();
    assert_eq!(numbers, [2, 3]);
    assert_eq!(changed.entities[&2], scene.entities[&2]);
}

#[test]
fn what_leads_nowhere_or_can_be_made_again_is_not_saved() {
    let mut world = world();
    let dead = world.spawn(()).unwrap();
    world.spawn((Follows(dead), Computed(1.0))).unwrap();
    world.despawn(dead);
    let scene = world.save_scene().unwrap();
    let components = scene.entities.values().next().unwrap();
    let ids: Vec<_> = components.keys().collect();
    assert_eq!(ids, ["test.follows"]);
    world.load_scene(&scene).unwrap();
    let follows = world.query::<&Follows>();
    assert_eq!(follows.iter().last(), Some(&Follows(Entity::default())));
}

#[test]
fn numbers_are_written_as_they_were_given() {
    let mut world = world();
    world.spawn(Position(0.4)).unwrap();
    let text = serde_json::to_string(&world.save_scene().unwrap()).unwrap();
    assert!(text.contains("\"value\":0.4}"), "{text}");
}

#[test]
fn a_scene_that_is_refused_changes_nothing() {
    let mut scene = sample().save_scene().unwrap();
    let last = scene.entities.values_mut().last().unwrap();
    let position = last.remove("test.position").unwrap();
    last.insert("test.unknown".to_owned(), position);
    let mut world = world();
    let error = world.load_scene(&scene).unwrap_err();
    assert_eq!(error, EcsError::UnknownComponent("test.unknown".to_owned()));
    assert_eq!(world.entity_count(), 0);
}

#[test]
fn entities_are_in_the_order_of_the_file_even_in_places_used_before() {
    let mut world = world();
    let old: Vec<_> = (0..4).map(|_| world.spawn(()).unwrap()).collect();
    for entity in old {
        world.despawn(entity);
    }
    let scene = sample().save_scene().unwrap();
    let entities = world.load_scene(&scene).unwrap();
    assert!(entities.is_sorted());
    let parent = entities[0];
    for _ in 0..2 {
        world.spawn(ChildOf(parent)).unwrap();
    }
    let copy = world.copy(&[parent]).unwrap()[0];
    assert!(world.sources::<ChildOf>(copy).is_sorted());
}

#[test]
fn what_would_be_lost_is_refused() {
    let refused = |change: fn(&mut Scene)| {
        let mut scene = sample().save_scene().unwrap();
        change(&mut scene);
        let mut world = world();
        let error = world.load_scene(&scene).unwrap_err().to_string();
        assert_eq!(world.entity_count(), 0);
        error
    };
    let error = refused(|scene| _ = scene.entities.remove(&0));
    assert!(error.contains("entity 0 is not in the scene"), "{error}");
    let error = refused(|scene| {
        let position = scene.entities.get_mut(&2).unwrap();
        position.get_mut("test.position").unwrap().version = 7;
    });
    assert!(error.contains("version 7 is newer than 1"), "{error}");
}

/// Nothing declares these components, which belong to the ECS.
#[test]
fn a_scene_with_an_instance_loads_in_a_world_without_prefabs() {
    let mut first = World::new();
    let root = first.spawn(Inactive).unwrap();
    first.spawn(ChildOf(root)).unwrap();
    first.save_prefab("light", root).unwrap();
    first.spawn_prefab("light").unwrap();
    let scene = first.save_scene().unwrap();

    let mut world = World::new();
    let entities = world.load_scene(&scene).unwrap();
    assert_eq!(entities.len(), 4);
    let children = world.query::<(&ChildOf, &PrefabInstance)>();
    assert_eq!(children.iter().count(), 2);
    for (parent, instance) in children.iter() {
        assert!(entities.contains(&instance.root));
        assert_eq!(instance.root, parent.0);
    }
}
