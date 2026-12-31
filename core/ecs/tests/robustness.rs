//! Plugin code can panic anywhere, even in destructors, and must never take the
//! world or the schedule down with it.

mod common;

use bevy_reflect::Reflect;
use bevy_reflect::std_traits::ReflectDefault;
use common::{Bomb, Position};
use ecs::{
    Access, Component, ComponentDescriptor, EcsError, Entity, Event, FnSystem, Host, Lifecycle,
    Phase, Resource, Schedule, World, component_from,
};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Resource)]
#[resource(id = "test.bomb")]
struct BombResource(#[allow(dead_code)] Bomb);

#[derive(Resource)]
#[resource(id = "test.score")]
struct Score(#[allow(dead_code)] u32);

#[derive(Event)]
struct BombEvent(#[allow(dead_code)] Bomb);

#[derive(Component, Reflect, Default)]
#[component(id = "test.renamed")]
struct Renamed(u32);

/// The same component, under another id.
///
/// # Arguments
///
/// * `descriptor` - The component.
/// * `id` - The other id.
fn with_id(mut descriptor: ComponentDescriptor, id: &'static str) -> ComponentDescriptor {
    descriptor.id = id;
    descriptor
}

/// Names of the systems, in order.
///
/// # Arguments
///
/// * `schedule` - The systems.
fn names(schedule: &Schedule) -> Vec<String> {
    let stats = schedule.stats().into_iter();
    stats.map(|system| system.name).collect()
}

#[test]
fn panicking_destructors_are_contained() {
    let mut world = World::new();
    world.insert_resource(BombResource(Bomb));
    assert!(world.remove_resource_by_id("test.bomb"));
    assert!(!world.has_resource("test.bomb"));

    world.emit(BombEvent(Bomb));
    world.emit(BombEvent(Bomb));
    world.advance_events();
    world.advance_events();
    world.emit(BombEvent(Bomb));
    world.clear_events();

    let bomb = Bomb;
    let subscription = world.subscribe::<BombEvent>(move |_, _, _| {
        let _ = &bomb;
    });
    assert!(world.unsubscribe(subscription));
}

#[test]
fn removing_a_system_with_a_panicking_destructor_works() {
    let mut schedule = Schedule::default();
    let bomb = Bomb;
    let system = FnSystem::new("broken", Access::new(), move |_| {
        let _ = &bomb;
    });
    let id = schedule.add(Phase::Update, system).unwrap();
    schedule.remove(&[id]);
    assert!(names(&schedule).is_empty());
}

#[test]
fn system_finds_its_place_again_after_an_absence() {
    let mut schedule = Schedule::default();
    let system = |name| FnSystem::new(name, Access::new().query::<&mut Position>(), |_| {});
    let first = schedule.add(Phase::Update, system("a")).unwrap();
    schedule.add(Phase::Update, system("b")).unwrap();
    schedule.remove(&[first]);
    schedule.add(Phase::Update, system("a")).unwrap();
    assert_eq!(names(&schedule), ["a", "b"]);
}

#[test]
fn closed_world_only_accepts_what_was_declared() {
    let mut world = World::new();
    world.register::<Position>().unwrap();
    world.declare_resource("test.score");
    world.set_closed(true);

    world.spawn(Position(1.0)).unwrap();
    let undeclared = Err(EcsError::Undeclared("test.renamed"));
    assert_eq!(world.spawn(Renamed(1)), undeclared);
    world.insert_resource(Score(1));
    assert!(world.remove_resource_by_id("test.score"));
    let refused = ecs::catch_panic(|| world.insert_resource(Score(1)).is_some());
    let message = "resource `test.score` was not declared by any plugin";
    assert_eq!(refused, Err(message.to_owned()));

    world.set_closed(false);
    world.spawn(Renamed(1)).unwrap();
}

/// The data follows its type, even if someone else takes the id at the same time.
#[test]
fn renamed_component_keeps_its_data() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.other")]
    struct Other(u32);

    let new = ComponentDescriptor::of::<Renamed>();
    let old = with_id(new, "test.old");
    let mut world = World::new();
    let row = world.spawn(()).unwrap();
    world.register_descriptor(old).unwrap();
    let count = world.component_descriptors().count();

    let prepared = world.prepare_components(&[new]).unwrap();
    world.commit_components(prepared);
    world.insert(row, Renamed(4)).unwrap();
    assert_eq!(world.component_descriptors().count(), count);

    let batch = [old, with_id(ComponentDescriptor::of::<Other>(), new.id)];
    let prepared = world.prepare_components(&batch).unwrap();
    world.commit_components(prepared);
    assert!(world.value(row, "test.renamed").is_none());
    let value = world.value(row, "test.old").unwrap().unwrap();
    assert_eq!(value, 4);
}

#[test]
fn two_definitions_of_a_component_are_refused() {
    let new = ComponentDescriptor::of::<Renamed>();
    let mut old = new;
    old.version = 0;
    let result = World::new().prepare_components(&[new, old]);
    assert!(matches!(
        result.err(),
        Some(EcsError::ComponentOutdated { .. })
    ));
}

#[test]
fn component_that_cannot_be_saved_is_refused_early() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.shared")]
    struct Shared(Arc<u32>);

    let result = World::new().prepare_components(&[ComponentDescriptor::of::<Shared>()]);
    let id = "test.shared";
    assert!(matches!(result.err(), Some(EcsError::Migration { id: found, .. }) if found == id));
}

#[test]
fn observer_of_a_renamed_component_still_runs() {
    let new = ComponentDescriptor::of::<Renamed>();
    let mut world = World::new();
    world.register_descriptor(with_id(new, "test.old")).unwrap();
    let prepared = world.prepare_components(&[new]).unwrap();
    world.commit_components(prepared);
    world
        .observe::<Renamed>(Lifecycle::Added, |_, _: Entity, deferred| {
            deferred.spawn(());
        })
        .unwrap();
    world.spawn(Renamed(1)).unwrap();
    world.flush();
    assert_eq!(world.entity_count(), 2);
}

#[test]
fn components_with_panicking_destructors_can_be_removed() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.explosive")]
    struct Explosive {
        #[reflect(ignore)]
        _bomb: Option<Bomb>,
    }

    let mut world = World::new();
    let mut spawn = || world.spawn(Explosive { _bomb: Some(Bomb) }).unwrap();
    let (first, _, _) = (spawn(), spawn(), spawn());
    assert!(world.despawn(first));
    assert!(!world.is_alive(first));

    let prepared = world
        .prepare_components(&[ComponentDescriptor::of::<Explosive>()])
        .unwrap();
    world.commit_components(prepared);
    assert_eq!(world.query::<&Explosive>().iter().count(), 2);
}

#[test]
fn types_that_only_sometimes_save_are_refused_too() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.list")]
    struct List(Vec<Arc<u32>>);

    #[derive(Reflect, Default, PartialEq, Eq, Hash)]
    struct Key(u32, u32);

    #[derive(Component, Reflect, Default)]
    #[component(id = "test.map")]
    struct Map(HashMap<Key, u32>);

    #[derive(Component, Reflect, Default)]
    #[component(id = "test.savable")]
    struct Savable(HashMap<String, Option<Vec<u32>>>, HashMap<u32, String>);

    let check = |descriptor| World::new().prepare_components(&[descriptor]).map(drop);
    assert!(check(ComponentDescriptor::of::<List>()).is_err());
    assert!(check(ComponentDescriptor::of::<Map>()).is_err());
    assert_eq!(check(ComponentDescriptor::of::<Savable>()), Ok(()));
}

/// What a list holds is made again from what was saved, without a value to start from.
#[test]
fn a_struct_in_a_list_needs_a_default_value_to_get_new_fields() {
    #[derive(Reflect, Default)]
    struct Item {
        size: f32,
    }

    #[derive(Component, Reflect, Default)]
    #[component(id = "test.rack")]
    struct Rack {
        items: Vec<Item>,
    }

    #[derive(Reflect, Default)]
    enum Content {
        #[default]
        Empty,
        Full {
            best: Item,
        },
    }

    #[derive(Component, Reflect, Default)]
    #[component(id = "test.crate")]
    struct Crate(Content);

    #[derive(Component, Reflect, Default)]
    #[component(id = "test.tray")]
    struct Tray {
        only: Item,
        pair: [Item; 2],
    }

    let check = |descriptor| World::new().prepare_components(&[descriptor]).map(drop);
    let refused = [
        ComponentDescriptor::of::<Rack>(),
        ComponentDescriptor::of::<Crate>(),
    ];
    for descriptor in refused {
        let error = check(descriptor).unwrap_err().to_string();
        assert!(
            error.contains("Item` needs `#[reflect(Default)]`"),
            "{error}"
        );
    }
    assert_eq!(check(ComponentDescriptor::of::<Tray>()), Ok(()));
    let tray = component_from::<Tray>(json!({ "only": {}, "pair": [{ "size": 2.0 }, {}] }));
    assert_eq!(tray.unwrap().pair[0].size, 2.0);
}

#[test]
fn a_field_added_to_what_a_list_holds_is_tolerated() {
    #[derive(Reflect, Default)]
    #[reflect(Default)]
    struct Item {
        size: f32,
        weight: f32,
    }

    #[derive(Component, Reflect, Default)]
    #[component(id = "test.shelf")]
    struct Shelf {
        items: Vec<Item>,
    }

    let descriptor = ComponentDescriptor::of::<Shelf>();
    assert!(World::new().prepare_components(&[descriptor]).is_ok());
    let shelf = component_from::<Shelf>(json!({ "items": [{ "size": 1.0 }] })).unwrap();
    assert_eq!((shelf.items[0].size, shelf.items[0].weight), (1.0, 0.0));
}
