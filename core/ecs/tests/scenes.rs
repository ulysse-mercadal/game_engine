mod common;

use bevy_reflect::Reflect;
use common::{Name, Position};
use ecs::{ChildOf, Component, EcsError, Entity, Scene, World};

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

#[test]
fn a_scene_comes_back_through_a_file() {
    let scene = sample().save_scene().unwrap();
    let text = serde_json::to_string(&scene).unwrap();
    let read: Scene = serde_json::from_str(&text).unwrap();
    assert_eq!(read, scene);

    // The entities do not get the same handles.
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
