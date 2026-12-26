mod common;

use common::{Name, Position, Velocity};
use ecs::{Access, Added, Changed, Entity, Inactive, Moment, With, Without, World};

/// A world whose entities have a position. Every other one also has a velocity.
///
/// # Arguments
///
/// * `count` - How many entities it has.
fn moving_world(count: u16) -> (World, Vec<Entity>) {
    let mut world = World::new();
    let entities = (0..count)
        .map(|i| {
            let entity = world.spawn(Position(f32::from(i))).unwrap();
            if i % 2 == 0 {
                world.insert(entity, Velocity(1.0)).unwrap();
            }
            entity
        })
        .collect();
    (world, entities)
}

#[test]
fn matches_only_entities_with_every_component() {
    let (world, _) = moving_world(10);
    let mut query = world.query::<(&mut Position, &Velocity)>();
    for (mut position, velocity) in &mut query {
        position.0 += velocity.0;
    }
    drop(query);

    let positions: Vec<_> = world
        .query::<&Position>()
        .iter()
        .map(|position| position.0)
        .collect();
    assert_eq!(positions, [1., 1., 3., 3., 5., 5., 7., 7., 9., 9.]);
}

#[test]
fn filters_and_optional_terms() {
    let (world, entities) = moving_world(4);
    let still: Vec<_> = world
        .query::<(Entity, With<Position>, Without<Velocity>)>()
        .iter()
        .map(|(entity, ..)| entity)
        .collect();
    assert_eq!(still, [entities[1], entities[3]]);

    let speeds: Vec<_> = world
        .query::<(&Position, Option<&Velocity>)>()
        .iter()
        .map(|(_, velocity)| velocity.map(|velocity| velocity.0))
        .collect();
    assert_eq!(speeds, [Some(1.0), None, Some(1.0), None]);
}

#[test]
fn unregistered_component_matches_nothing() {
    let (world, _) = moving_world(4);
    assert_eq!(world.query::<(&Position, &Name)>().iter().count(), 0);
    let without = world.query::<(&Position, Without<Name>)>();
    assert_eq!(without.iter().count(), 4);
}

/// The last row takes the place of a removed one, with its own state.
#[test]
fn disabled_components_are_hidden_but_kept() {
    let (mut world, entities) = moving_world(4);
    assert!(world.set_enabled::<Position>(entities[0], false));
    assert_eq!(world.query::<&Position>().iter().count(), 3);
    assert!(world.query::<&Position>().get(entities[0]).is_none());
    assert_eq!(*world.get::<Position>(entities[0]).unwrap(), Position(0.0));

    world.despawn(entities[1]);
    assert_eq!(world.is_enabled::<Position>(entities[0]), Some(false));
    assert_eq!(world.is_enabled::<Position>(entities[3]), Some(true));

    world.set_enabled::<Position>(entities[0], true);
    assert_eq!(world.query::<&Position>().iter().count(), 3);
}

#[test]
fn only_written_components_count_as_changed() {
    let (mut world, entities) = moving_world(4);
    let start = world.moment();

    for mut position in &mut world.query::<&mut Position>() {
        if position.0 == 2.0 {
            position.0 = 5.0;
        }
        position.set_if_neq(Position(position.0));
    }
    let added = world.spawn(Position(9.0)).unwrap();

    let changed = world.query_since::<(Entity, Changed<Position>)>(start);
    let changed: Vec<_> = changed.iter().map(|(entity, ())| entity).collect();
    assert_eq!(changed, [entities[2], added]);
    let new = world.query_since::<(Entity, Added<Position>)>(start);
    let new: Vec<_> = new.iter().map(|(entity, ())| entity).collect();
    assert_eq!(new, [added]);
}

#[test]
fn read_only_queries_overlap() {
    let (world, entities) = moving_world(4);
    let query = world.query::<&Position>();
    let other = world.query::<(&Position, &Velocity)>();
    let (a, b) = (query.get(entities[0]), query.get(entities[1]));
    assert!(a.unwrap().0 < b.unwrap().0);
    assert_eq!(other.iter().count(), 2);
}

#[test]
#[should_panic(expected = "component `test.position` is already borrowed")]
fn overlapping_writes_are_refused() {
    let (world, _) = moving_world(1);
    let _first = world.query::<&mut Position>();
    let _second = world.query::<&Position>();
}

#[test]
fn parallel_iteration_visits_each_entity_once() {
    let count = if cfg!(miri) { 4100 } else { 20_001 };
    let (world, _) = moving_world(count);
    let mut query = world.query::<(&mut Position, Option<&Velocity>)>();
    query.par_for_each(|(mut position, _)| position.0 += 1.0);
    drop(query);

    let positions = world.query::<&Position>();
    let expected = (0..count).map(|i| f32::from(i) + 1.0);
    assert!(positions.iter().map(|position| position.0).eq(expected));
}

#[test]
fn enabled_component_counts_as_added() {
    let (mut world, entities) = moving_world(2);
    world.set_enabled::<Position>(entities[0], false);
    let start = world.moment();
    assert_eq!(world.query::<With<Position>>().iter().count(), 1);

    world.set_enabled::<Position>(entities[0], true);
    let added = world.query_since::<(Entity, Added<Position>)>(start);
    let added: Vec<_> = added.iter().map(|(entity, ())| entity).collect();
    assert_eq!(added, [entities[0]]);
}

#[test]
fn a_component_that_queries_stop_to_see_is_lost() {
    let (mut world, entities) = moving_world(4);
    let start = world.moment();
    assert!(!world.lost_since::<Position>(start));
    assert!(!world.lost_since::<Position>(Moment::default()));

    let changes: [&dyn Fn(&mut World); 4] = [
        &|world| assert!(world.set_enabled::<Position>(entities[0], false)),
        &|world| assert!(world.remove::<Position>(entities[1]).is_some()),
        &|world| assert!(world.despawn(entities[2])),
        &|world| assert!(world.insert(entities[3], Inactive).unwrap().is_none()),
    ];
    for change in changes {
        let before = world.moment();
        change(&mut world);
        assert!(world.lost_since::<Position>(before));
        assert!(!world.lost_since::<Position>(world.moment()));
    }
    let before = world.moment();
    world.set_enabled::<Position>(entities[0], true);
    assert!(!world.lost_since::<Position>(before));
}

#[test]
fn the_entities_that_lost_a_component_are_known_until_there_are_too_many() {
    let (mut world, entities) = moving_world(10_000);
    let start = world.moment();
    assert_eq!(world.losses_since::<Position>(start), Some(Vec::new()));
    world.despawn(entities[3]);
    let middle = world.moment();
    world.set_enabled::<Position>(entities[5], false);
    let losses = |world: &World, moment| world.losses_since::<Position>(moment);
    assert_eq!(losses(&world, start).unwrap().len(), 2);
    assert_eq!(losses(&world, middle), Some(vec![entities[5]]));
    assert_eq!(losses(&world, Moment::default()), None);

    for entity in &entities[1000..9000] {
        world.remove::<Position>(*entity);
    }
    assert_eq!(losses(&world, middle), None);
    let end = world.moment();
    world.despawn(entities[7]);
    assert_eq!(losses(&world, end), Some(vec![entities[7]]));
}

#[test]
fn the_moments_of_another_world_are_before_everything() {
    let (world, _) = moving_world(3);
    let other = World::new().moment();
    assert!(world.knows(world.moment()) && !world.knows(other));
    let changed = world.query_since::<Changed<Position>>(other);
    assert_eq!(changed.iter().count(), 3);
    let changed = world.query_since::<Changed<Position>>(world.moment());
    assert_eq!(changed.iter().count(), 0);
}

#[test]
fn replacing_a_disabled_component_does_not_enable_it() {
    let (mut world, entities) = moving_world(1);
    world.set_enabled::<Position>(entities[0], false);
    world.insert(entities[0], Position(3.0)).unwrap();
    assert_eq!(world.is_enabled::<Position>(entities[0]), Some(false));
}

#[test]
#[should_panic(expected = "a query cannot write component `test.position`")]
fn declaring_a_query_that_conflicts_with_itself_is_refused() {
    let _ = Access::new().query::<(&mut Position, Changed<Position>)>();
}
