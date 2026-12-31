mod common;

use bevy_reflect::Reflect;
use common::{Name, Position, Velocity};
use ecs::{Changed, ChildOf, Component, EcsError, Entity, Event, Host, Lifecycle, Resource, World};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Component, Reflect, Default)]
#[component(id = "test.position")]
struct Impostor(u8);

#[test]
fn components_are_inserted_replaced_and_removed() {
    let mut world = World::new();
    let entity = world.spawn((Position(1.0), Name("a".into()))).unwrap();

    assert_eq!(*world.get::<Position>(entity).unwrap(), Position(1.0));
    assert_eq!(world.insert(entity, Position(2.0)), Ok(Some(Position(1.0))));
    assert_eq!(world.remove::<Position>(entity), Some(Position(2.0)));
    assert_eq!(world.remove::<Position>(entity), None);
    assert_eq!(*world.get::<Name>(entity).unwrap(), Name("a".into()));
}

#[test]
fn stale_handle_never_reaches_the_new_entity() {
    let mut world = World::new();
    let old = world.spawn(Position(1.0)).unwrap();
    world.despawn(old);
    let new = world.spawn(Position(2.0)).unwrap();
    assert_eq!(old.index(), new.index());

    assert!(!world.despawn(old));
    assert!(world.get::<Position>(old).is_none());
    assert!(world.get_mut::<Position>(old).is_none());
    assert_eq!(world.remove::<Position>(old), None);
    assert_eq!(
        world.insert(old, Position(3.0)),
        Err(EcsError::DeadEntity(old))
    );
    assert_eq!(*world.get::<Position>(new).unwrap(), Position(2.0));
}

#[test]
fn restored_entity_keeps_its_handle() {
    let mut world = World::new();
    let entity = world.spawn(Position(1.0)).unwrap();
    world.despawn(entity);

    assert_eq!(world.restore(entity), Ok(()));
    assert_eq!(world.restore(entity), Err(EcsError::IndexInUse(entity)));
    world.insert(entity, Position(1.0)).unwrap();
    let other = world.spawn(()).unwrap();
    assert_ne!(entity.index(), other.index());
}

#[test]
fn two_types_cannot_share_an_id() {
    let mut world = World::new();
    world.register::<Position>().unwrap();
    assert!(matches!(
        world.register::<Impostor>(),
        Err(EcsError::ComponentConflict { .. })
    ));
    assert!(world.spawn(Impostor(1)).is_err());
    assert_eq!(world.entity_count(), 0);
}

#[test]
fn despawn_drops_every_component() {
    let mut world = World::new();
    let entities: Vec<_> = (0..10)
        .map(|i| world.spawn((Name(i.to_string()), Position(0.0))).unwrap())
        .collect();
    for entity in entities.iter().step_by(2) {
        world.despawn(*entity);
    }

    let names: Vec<_> = world
        .query::<&Name>()
        .iter()
        .map(|name| name.0.clone())
        .collect();
    assert_eq!(names.len(), 5);
    for (i, entity) in entities.iter().enumerate().skip(1).step_by(2) {
        assert_eq!(world.get::<Name>(*entity).unwrap().0, i.to_string());
    }
}

#[test]
fn resources_are_shared_by_id() {
    #[derive(Resource, Debug, PartialEq)]
    #[resource(id = "test.gravity")]
    struct Gravity(f32);

    let mut world = World::new();
    assert!(world.resource::<Gravity>().is_none());
    world.insert_resource(Gravity(9.8));
    world.resource_mut::<Gravity>().unwrap().0 = 1.6;
    assert_eq!(world.remove_resource(), Some(Gravity(1.6)));
}

#[test]
fn deferred_changes_wait_for_the_flush() {
    let mut world = World::new();
    let doomed = world.spawn(Position(0.0)).unwrap();

    let mut deferred = world.deferred();
    let spawned = deferred.spawn(Position(1.0));
    deferred.insert(spawned, Velocity(2.0));
    deferred.despawn(doomed);
    deferred.insert(doomed, Velocity(1.0));
    assert!(world.is_alive(doomed));
    assert!(!world.is_alive(spawned));

    world.flush();
    assert!(!world.is_alive(doomed));
    assert_eq!(*world.get::<Velocity>(spawned).unwrap(), Velocity(2.0));
}

#[test]
fn removed_observer_still_reads_the_value() {
    let mut world = World::new();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    world
        .observe::<Name>(Lifecycle::Removed, move |world, entity, _| {
            let name = world.get::<Name>(entity).unwrap().0.clone();
            log.lock().unwrap().push(name);
        })
        .unwrap();

    let a = world.spawn(Name("a".into())).unwrap();
    let b = world.spawn(Name("b".into())).unwrap();
    world.remove::<Name>(a);
    world.despawn(b);
    assert_eq!(*seen.lock().unwrap(), ["a", "b"]);
}

#[test]
fn added_observer_ignores_replacements() {
    let mut world = World::new();
    let count = Arc::new(AtomicU32::new(0));
    let counter = count.clone();
    let id = world
        .observe::<Position>(Lifecycle::Added, move |_, entity, deferred| {
            counter.fetch_add(1, Ordering::Relaxed);
            deferred.insert(entity, Velocity(1.0));
        })
        .unwrap();

    let entity = world.spawn(Position(0.0)).unwrap();
    world.insert(entity, Position(1.0)).unwrap();
    assert_eq!(count.load(Ordering::Relaxed), 1);
    world.flush();
    assert!(world.has::<Velocity>(entity));

    assert!(world.unsubscribe(id));
    world.spawn(Position(0.0)).unwrap();
    assert_eq!(count.load(Ordering::Relaxed), 1);
}

#[derive(Event)]
struct Killed(Entity);

#[test]
fn subscribers_react_at_the_flush() {
    let mut world = World::new();
    world.subscribe::<Killed>(|_, event, deferred| deferred.despawn(event.0));
    let entity = world.spawn(()).unwrap();

    world.emit(Killed(entity));
    assert!(world.is_alive(entity));
    world.flush();
    assert!(!world.is_alive(entity));
}

#[test]
fn panicking_subscriber_is_removed_and_reported() {
    let mut world = World::new();
    let calls = Arc::new(AtomicU32::new(0));
    let counter = calls.clone();
    let id = world.subscribe::<Killed>(|_, _, _| panic!("broken plugin"));
    world.subscribe::<Killed>(move |_, _, _| {
        counter.fetch_add(1, Ordering::Relaxed);
    });

    for _ in 0..2 {
        world.emit(Killed(Entity::new(0, 0)));
        world.flush();
    }
    let failures = world.take_failures();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].id, Some(id));
    assert_eq!(failures[0].message, "broken plugin");
    assert_eq!(calls.load(Ordering::Relaxed), 2);
}

#[test]
fn endless_event_chain_does_not_hang() {
    let mut world = World::new();
    world.subscribe::<Killed>(|_, event, deferred| deferred.emit(Killed(event.0)));
    world.emit(Killed(Entity::new(0, 0)));
    world.flush();
}

#[test]
fn stats_count_components() {
    let mut world = World::new();
    world.spawn(Position(0.0)).unwrap();
    let stats = world.component_stats();
    assert_eq!((stats[0].id, stats[0].count), ("test.position", 1));
    assert!(stats[0].memory_bytes > 0);
}

#[test]
fn failed_change_is_blamed_on_its_callback() {
    let mut world = World::new();
    let id = world.subscribe::<Killed>(|_, _, deferred| {
        deferred.spawn(Position(1.0));
        deferred.run(|_| panic!("broken plugin"));
        deferred.spawn(Position(2.0));
    });

    for _ in 0..2 {
        world.emit(Killed(Entity::new(0, 0)));
        world.flush();
    }
    let failures = world.take_failures();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].id, Some(id));
    assert_eq!(world.query::<&Position>().iter().count(), 2);
}

#[test]
fn panicking_callback_leaves_no_entity_behind() {
    let mut world = World::new();
    world.subscribe::<Killed>(|_, _, deferred| {
        deferred.spawn(Position(1.0));
        panic!("broken plugin");
    });
    world.emit(Killed(Entity::new(0, 0)));
    world.flush();
    assert_eq!(world.entity_count(), 0);
}

#[test]
fn deferred_component_conflict_is_reported() {
    let mut world = World::new();
    world.register::<Position>().unwrap();
    world.deferred().spawn(Impostor(1));
    world.flush();

    let failures = world.take_failures();
    assert_eq!(failures[0].id, None);
    assert!(failures[0].message.contains("already registered"));
    assert_eq!(world.entity_count(), 0);
}

#[test]
fn clearing_events_includes_deferred_ones() {
    let mut world = World::new();
    let calls = Arc::new(AtomicU32::new(0));
    let counter = calls.clone();
    world.subscribe::<Killed>(move |_, _, _| {
        counter.fetch_add(1, Ordering::Relaxed);
    });
    world.emit(Killed(Entity::new(0, 0)));
    world.deferred().emit(Killed(Entity::new(0, 0)));
    world.clear_events();
    world.flush();
    assert_eq!(calls.load(Ordering::Relaxed), 0);
}

#[test]
fn observers_follow_the_enabled_state() {
    let mut world = World::new();
    let moments = Arc::new(Mutex::new(Vec::new()));
    for moment in [Lifecycle::Enabled, Lifecycle::Disabled] {
        let moments = moments.clone();
        world
            .observe::<Position>(moment, move |_, _, _| moments.lock().unwrap().push(moment))
            .unwrap();
    }
    let entity = world.spawn(Position(0.0)).unwrap();
    for enabled in [false, false, true, true] {
        world.set_enabled::<Position>(entity, enabled);
    }
    let expected = [Lifecycle::Disabled, Lifecycle::Enabled];
    assert_eq!(*moments.lock().unwrap(), expected);
}

#[test]
fn flush_limit_keeps_the_remaining_changes() {
    let mut world = World::new();
    let calls = Arc::new(AtomicU32::new(0));
    let counter = calls.clone();
    world.subscribe::<Killed>(move |_, event, deferred| {
        if counter.fetch_add(1, Ordering::Relaxed) < 99 {
            deferred.emit(Killed(event.0));
        }
    });
    world.emit(Killed(Entity::new(0, 0)));
    world.flush();
    assert!(calls.load(Ordering::Relaxed) < 100);
    world.flush();
    assert_eq!(calls.load(Ordering::Relaxed), 100);
}

#[test]
fn a_component_is_read_and_changed_without_its_type() {
    let mut world = World::new();
    let entity = world.spawn(Position(1.0)).unwrap();
    let id = Position::ID;
    let read = |world: &World| {
        let mut value = None;
        let is_there = world.inspect_by_id(entity, id, |position| {
            value = position.try_downcast_ref::<Position>().map(|it| it.0);
        });
        assert!(is_there);
        value
    };
    assert_eq!(read(&world), Some(1.0));

    let before = world.moment();
    assert!(!world.edit_by_id(entity, id, |_| false));
    let changed = |world: &World| {
        let changes = world.query_since::<(Entity, Changed<Position>)>(before);
        changes.iter().count()
    };
    assert_eq!(changed(&world), 0);
    assert!(world.edit_by_id(entity, id, |position| {
        *position.try_downcast_mut::<Position>().unwrap() = Position(2.0);
        true
    }));
    assert_eq!(read(&world), Some(2.0));
    assert_eq!(changed(&world), 1);

    assert!(!world.edit_by_id(entity, "test.unknown", |_| true));
    assert!(!world.edit_by_id(entity, Name::ID, |_| true));
    let child = world.spawn(ChildOf(entity)).unwrap();
    assert!(!world.edit_by_id(child, ChildOf::ID, |_| true));
}

/// The one that is not declared comes last, once the others could have been inserted.
#[test]
fn a_late_bundle_with_an_undeclared_component_leaves_nothing() {
    let mut world = World::new();
    world.register::<Position>().unwrap();
    let entity = world.spawn(()).unwrap();
    world.set_closed(true);
    let bundle = (Position(1.0), Name("a".into()));
    world.deferred().insert(entity, bundle);
    world.flush();
    assert_eq!(world.take_failures().len(), 1);
    assert!(!world.has::<Position>(entity));
}

/// It is the first relation of its kind, so nothing is known about it yet.
#[test]
fn a_late_bundle_with_a_link_to_itself_is_ignored() {
    let mut world = World::new();
    let entity = world.spawn(()).unwrap();
    let bundle = (Position(1.0), ChildOf(entity));
    world.deferred().insert(entity, bundle);
    world.flush();
    assert!(!world.has::<Position>(entity));
    assert!(world.take_failures().is_empty());
}
