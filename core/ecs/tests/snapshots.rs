mod common;

use bevy_reflect::Reflect;
use common::{Name, Position};
use ecs::{
    ChildOf, Component, ComponentDescriptor, Entity, Host, Inactive, Lifecycle, Prefab, World,
};

#[derive(Component, Reflect, Default, Clone, Copy, PartialEq, Debug)]
#[component(id = "test.follows")]
struct Follows(Entity);

#[test]
fn a_world_comes_back_as_it_was() {
    let mut world = World::new();
    let children = [(); 3].map(|()| world.spawn(Position(1.0)).unwrap());
    let root = world.spawn((Name("root".into()), Inactive)).unwrap();
    let order = [children[2], children[0], children[1]];
    for child in order {
        world.insert(child, ChildOf(root)).unwrap();
    }
    world.insert(children[0], Follows(children[2])).unwrap();
    world.set_enabled::<Position>(children[1], false);
    let before = world.save_scene().unwrap();

    let snapshot = world.snapshot().unwrap();
    world.despawn(root);
    let added = [(); 5].map(|()| world.spawn(Position(9.0)).unwrap());
    assert!(world.go_back(snapshot).is_empty());

    assert_eq!(world.save_scene().unwrap(), before);
    assert_eq!(world.sources::<ChildOf>(root), order);
    assert_eq!(world.get::<Follows>(children[0]).unwrap().0, children[2]);
    assert_eq!(world.is_enabled::<Position>(children[1]), Some(false));
    assert!(!world.is_active(children[1]));
    assert!(added.iter().all(|entity| !world.is_alive(*entity)));
}

#[test]
fn callbacks_leave_nothing_in_the_world() {
    let mut world = World::new();
    for moment in [Lifecycle::Added, Lifecycle::Removed] {
        let observe = world.observe::<Position>(moment, |_, _, deferred| {
            deferred.spawn(Name("effect".into()));
        });
        observe.unwrap();
    }
    let entity = world.spawn(Position(1.0)).unwrap();
    world.flush();
    assert_eq!(world.entity_count(), 2);
    let snapshot = world.snapshot().unwrap();
    world.despawn(entity);

    assert!(world.go_back(snapshot).is_empty());
    world.flush();
    assert_eq!(world.entity_count(), 2);
    assert!(world.is_alive(entity));
}

#[test]
fn what_cannot_come_back_is_told() {
    #[derive(Component, Reflect, Default, Clone, Copy)]
    #[component(id = "test.speed")]
    struct Speed(f32);

    mod after {
        use super::*;

        #[derive(Component, Reflect, Default, Clone, PartialEq, Debug)]
        #[component(id = "test.speed", version = 1)]
        pub struct Speed(pub String);
    }

    let mut world = World::new();
    let entity = world.spawn((Position(1.0), Speed(2.0))).unwrap();
    let snapshot = world.snapshot().unwrap();
    world.remove::<Speed>(entity);
    let new = [ecs::ComponentDescriptor::of::<after::Speed>()];
    let prepared = world.prepare_components(&new).unwrap();
    world.commit_components(prepared);

    assert_eq!(world.go_back(snapshot).len(), 1);
    assert!(world.has::<Position>(entity));
    assert!(!world.has::<after::Speed>(entity));
}

/// A plugin can be compiled again while a game runs.
#[test]
fn prefabs_that_come_back_follow_renamed_components() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.place")]
    struct Place(f32);

    let mut world = World::new();
    let mut old = ComponentDescriptor::of::<Place>();
    old.id = "test.old_place";
    world.register_descriptor(old).unwrap();
    let text = r#"{ "nodes": { "0": { "parent": null, "components": {
        "test.old_place": { "version": 1, "enabled": true, "value": 3.0 }
    } } } }"#;
    let prefab: Prefab = serde_json::from_str(text).unwrap();
    world.set_prefab("light", prefab).unwrap();
    let snapshot = world.snapshot().unwrap();
    let descriptor = ComponentDescriptor::of::<Place>();
    let prepared = world.prepare_components(&[descriptor]).unwrap();
    world.commit_components(prepared);

    assert!(world.go_back(snapshot).is_empty());
    let root = &world.prefab("light").unwrap().nodes[&Prefab::ROOT];
    let ids: Vec<_> = root.components.keys().map(String::as_str).collect();
    assert_eq!(ids, ["test.place"]);
}
