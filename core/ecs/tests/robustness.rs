//! Plugin code can panic anywhere, even in destructors, and must never take the
//! world or the schedule down with it.

mod common;

use bevy_reflect::Reflect;
use common::Position;
use ecs::{
    Access, Component, ComponentDescriptor, EcsError, Entity, Event, FnSystem, Lifecycle, Phase,
    Resource, Schedule, World,
};
use std::sync::Arc;
use std::time::Duration;

const FRAME: Duration = Duration::from_millis(16);

/// Panics when dropped, unless a panic is already going on.
struct Bomb;

impl Drop for Bomb {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            panic!("boom");
        }
    }
}

#[derive(Resource)]
#[resource(id = "test.bomb")]
struct BombResource(#[allow(dead_code)] Bomb);

#[derive(Event)]
struct BombEvent(#[allow(dead_code)] Bomb);

#[derive(Component, Reflect, Default)]
#[component(id = "test.renamed")]
struct Renamed(u32);

fn with_id(mut descriptor: ComponentDescriptor, id: &'static str) -> ComponentDescriptor {
    descriptor.id = id;
    descriptor
}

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
fn panicking_destructor_of_a_dropped_change_is_contained() {
    let (mut world, mut schedule) = (World::new(), Schedule::default());
    let system = FnSystem::new("broken", Access::new(), |ctx| {
        let bomb = Bomb;
        ctx.deferred().run(move |_| {
            let _bomb = bomb;
        });
        panic!("no config");
    });
    schedule.add(Phase::Update, system).unwrap();
    schedule.run(&mut world, FRAME);
    assert_eq!(schedule.take_failures()[0].message, "no config");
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
    world.declare_resource("test.bomb");
    world.set_closed(true);

    world.spawn(Position(1.0)).unwrap();
    let undeclared = Err(EcsError::Undeclared("test.renamed"));
    assert_eq!(world.spawn(Renamed(1)), undeclared);
    world.insert_resource(BombResource(Bomb));
    assert!(world.remove_resource_by_id("test.bomb"));
    let refused = ecs::catch_panic(|| world.insert_resource(BombResource(Bomb)).is_some());
    let message = "resource `test.bomb` was not declared by any plugin";
    assert_eq!(refused, Err(message.to_owned()));

    world.set_closed(false);
    world.spawn(Renamed(1)).unwrap();
}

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

    // Someone else takes the old id at the same time: the data has two heirs.
    let heirs = [old, with_id(ComponentDescriptor::of::<Other>(), new.id)];
    let result = world.prepare_components(&heirs);
    assert!(matches!(
        result.err(),
        Some(EcsError::ComponentConflict { .. })
    ));

    let prepared = world.prepare_components(&[old]).unwrap();
    world.commit_components(prepared);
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
