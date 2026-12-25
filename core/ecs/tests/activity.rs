mod common;

use common::{Position, Velocity};
use ecs::{ChildOf, ComponentDescriptor, Entity, Host, Inactive, Lifecycle, World};
use std::sync::{Arc, Mutex};

/// The entities whose position queries see.
///
/// # Arguments
///
/// * `world` - The world.
fn seen(world: &World) -> Vec<Entity> {
    let positions = world.query::<(Entity, &Position)>();
    let mut seen: Vec<_> = positions.iter().map(|(entity, _)| entity).collect();
    seen.sort();
    seen
}

/// An entity, its child, and the child of its child.
///
/// # Arguments
///
/// * `world` - The world.
fn family(world: &mut World) -> [Entity; 3] {
    let top = world.spawn(Position(0.0)).unwrap();
    let middle = world.spawn((Position(1.0), ChildOf(top))).unwrap();
    let bottom = world.spawn((Position(2.0), ChildOf(middle))).unwrap();
    [top, middle, bottom]
}

#[test]
fn an_inactive_entity_is_put_aside_with_its_children() {
    let mut world = World::new();
    let [top, middle, bottom] = family(&mut world);
    world.insert(middle, Inactive).unwrap();
    assert_eq!(seen(&world), [top]);
    assert!(world.is_active(top) && !world.is_active(bottom));
    assert!(world.has::<Position>(bottom));

    world.remove::<Inactive>(middle);
    assert_eq!(seen(&world), [top, middle, bottom]);
}

#[test]
fn components_get_their_own_state_back() {
    let mut world = World::new();
    let [top, middle, _] = family(&mut world);
    world.set_enabled::<Position>(top, false);
    world.insert(top, Inactive).unwrap();
    world.set_enabled::<Position>(middle, false);
    assert_eq!(world.is_enabled::<Position>(middle), Some(false));
    world.set_enabled::<Position>(top, true);
    assert_eq!(seen(&world), []);

    world.set_enabled::<Inactive>(top, false);
    assert_eq!(seen(&world).len(), 2);
    assert!(!seen(&world).contains(&middle));
}

#[test]
fn an_entity_follows_its_new_parent() {
    let mut world = World::new();
    let [top, middle, bottom] = family(&mut world);
    world.insert(middle, Inactive).unwrap();
    world.insert(bottom, ChildOf(top)).unwrap();
    assert_eq!(seen(&world), [top, bottom]);
    world.insert(bottom, ChildOf(middle)).unwrap();
    assert_eq!(seen(&world), [top]);
    world.remove::<ChildOf>(bottom);
    assert_eq!(seen(&world), [top, bottom]);
}

#[test]
fn both_the_entity_and_its_parent_have_to_be_active() {
    let mut world = World::new();
    let [top, middle, bottom] = family(&mut world);
    world.insert(top, Inactive).unwrap();
    world.insert(middle, Inactive).unwrap();
    world.remove::<Inactive>(top);
    assert_eq!(seen(&world), [top]);
    world.remove::<Inactive>(middle);
    assert_eq!(seen(&world), [top, middle, bottom]);
}

/// What says who the parent of an entity is stays visible.
#[test]
fn what_is_added_later_is_put_aside_too() {
    let mut world = World::new();
    let entity = world.spawn(Inactive).unwrap();
    world.insert(entity, Position(1.0)).unwrap();
    let child = world.spawn((ChildOf(entity), Position(2.0))).unwrap();
    assert_eq!(seen(&world), []);
    assert_eq!(world.query::<&ChildOf>().iter().count(), 1);

    world.despawn(entity);
    assert!(!world.is_alive(child));
    let other = world.spawn(Position(3.0)).unwrap();
    assert_eq!(seen(&world), [other]);
}

#[test]
fn observers_hear_about_it() {
    let mut world = World::new();
    let heard = Arc::new(Mutex::new(Vec::new()));
    for moment in [Lifecycle::Added, Lifecycle::Enabled, Lifecycle::Disabled] {
        let heard = heard.clone();
        let observed = world.observe::<Position>(moment, move |_, _, _| {
            heard.lock().unwrap().push(moment);
        });
        observed.unwrap();
    }
    let entity = world.spawn((Inactive, Position(0.0))).unwrap();
    world.flush();
    world.remove::<Inactive>(entity);
    world.flush();
    let expected = [Lifecycle::Added, Lifecycle::Disabled, Lifecycle::Enabled];
    assert_eq!(*heard.lock().unwrap(), expected);
}

#[test]
fn groups_and_reloads_leave_inactive_entities_out() {
    let mut world = World::new();
    world.group::<(Position, Velocity)>().unwrap();
    let mut entities = Vec::new();
    for index in 0..4 {
        let index = index as f32;
        entities.push(world.spawn((Position(index), Velocity(index))).unwrap());
    }
    world.insert(entities[1], Inactive).unwrap();
    let moving = |world: &World| {
        let moving = world.query::<(&Position, &Velocity)>();
        let mut moving: Vec<_> = moving.iter().map(|(place, _)| place.0).collect();
        moving.sort_by(f32::total_cmp);
        moving
    };
    assert_eq!(moving(&world), [0.0, 2.0, 3.0]);

    let position = [ComponentDescriptor::of::<Position>()];
    let prepared = world.prepare_components(&position).unwrap();
    world.commit_components(prepared);
    assert_eq!(moving(&world), [0.0, 2.0, 3.0]);
    world.remove::<Inactive>(entities[1]);
    assert_eq!(moving(&world), [0.0, 1.0, 2.0, 3.0]);
}
