mod common;

use bevy_reflect::Reflect;
use common::{Name, Position};
use ecs::{
    Added, Component, ComponentDescriptor, EcsError, Entity, Host, Lifecycle, MigrationError,
    Value, World,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// The next version of `Position`: other type, other fields, same id.
#[derive(Component, Reflect, Default, Debug, PartialEq)]
#[component(id = "test.position", version = 2, migrate = position_to_v2)]
struct PositionV2 {
    x: f32,
    y: f32,
}

/// Turns the number of the first version into a struct.
///
/// # Arguments
///
/// * `from` - Version that saved the data.
/// * `old` - The data.
fn position_to_v2(from: u32, old: Value) -> Result<Value, MigrationError> {
    match from {
        1 => Ok(serde_json::json!({ "x": old })),
        _ => Err(MigrationError(format!("unknown version {from}"))),
    }
}

/// Rebuilds the storage of a component, like a plugin that was reloaded.
///
/// # Arguments
///
/// * `world` - The world.
fn replace<T: Component>(world: &mut World) -> Result<(), EcsError> {
    let prepared = world.prepare_components(&[ComponentDescriptor::of::<T>()])?;
    world.commit_components(prepared);
    Ok(())
}

#[test]
fn data_moves_to_the_new_definition() {
    let mut world = World::new();
    let a = world.spawn((Position(1.0), Name("a".into()))).unwrap();
    let b = world.spawn(Position(2.0)).unwrap();
    world.set_enabled::<Position>(b, false);
    let start = world.moment();

    replace::<PositionV2>(&mut world).unwrap();

    let expected = PositionV2 { x: 1.0, y: 0.0 };
    assert_eq!(*world.get::<PositionV2>(a).unwrap(), expected);
    assert_eq!(world.get::<PositionV2>(b).unwrap().x, 2.0);
    assert_eq!(world.is_enabled::<PositionV2>(b), Some(false));
    assert!(world.get::<Position>(a).is_none());

    let added = world.query_since::<(Entity, Added<PositionV2>)>(start);
    assert_eq!(added.iter().count(), 1);
    drop(added);
    assert!(world.despawn(a));
    assert_eq!(world.query::<&PositionV2>().iter().count(), 0);
}

#[test]
fn failed_migration_changes_nothing() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.position", version = 3, migrate = position_to_v2)]
    struct PositionV3(f32);

    let mut world = World::new();
    replace::<PositionV2>(&mut world).unwrap();
    let entity = world.spawn(PositionV2 { x: 1.0, y: 2.0 }).unwrap();
    let error = replace::<PositionV3>(&mut world).unwrap_err();
    assert!(matches!(
        error,
        EcsError::Migration {
            id: "test.position",
            ..
        }
    ));
    assert_eq!(world.get::<PositionV2>(entity).unwrap().y, 2.0);
}

#[test]
fn two_components_of_a_batch_cannot_share_an_id() {
    let mut world = World::new();
    let batch = [
        ComponentDescriptor::of::<Position>(),
        ComponentDescriptor::of::<PositionV2>(),
    ];
    let result = world.prepare_components(&batch);
    assert!(matches!(
        result.err(),
        Some(EcsError::ComponentConflict { .. })
    ));
}

#[test]
fn observers_stay_on_the_component() {
    let mut world = World::new();
    let count = Arc::new(AtomicU32::new(0));
    let counter = count.clone();
    world
        .observe::<Position>(Lifecycle::Added, move |_, _, _| {
            counter.fetch_add(1, Ordering::Relaxed);
        })
        .unwrap();
    replace::<PositionV2>(&mut world).unwrap();
    world.spawn(PositionV2::default()).unwrap();
    assert_eq!(count.load(Ordering::Relaxed), 1);
}
