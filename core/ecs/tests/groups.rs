mod common;

use common::{Name, Position, Velocity};
use ecs::{Added, Changed, ComponentDescriptor, EcsError, Entity, With, Without, World};
use std::collections::BTreeMap;

/// Small generator, so that a failure can be reproduced.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }
}

/// Position and velocity of an entity, and whether each one is enabled.
#[derive(Clone, Copy, Default, Debug)]
struct Expected {
    position: Option<(f32, bool)>,
    velocity: Option<(f32, bool)>,
}

fn visible(component: Option<(f32, bool)>) -> Option<f32> {
    component
        .filter(|(_, enabled)| *enabled)
        .map(|(value, _)| value)
}

fn check(world: &World, expected: &BTreeMap<Entity, Expected>) {
    let both = expected.iter().filter_map(|(entity, expected)| {
        Some((
            *entity,
            visible(expected.position)?,
            visible(expected.velocity)?,
        ))
    });
    let mut found: Vec<_> = world
        .query::<(Entity, &Position, &Velocity)>()
        .iter()
        .map(|(entity, position, velocity)| (entity, position.0, velocity.0))
        .collect();
    found.sort_by_key(|(entity, ..)| *entity);
    assert_eq!(found, both.collect::<Vec<_>>());

    let positions = expected.iter().filter_map(|(entity, expected)| {
        let position = visible(expected.position)?;
        Some((*entity, position, visible(expected.velocity)))
    });
    let mut found: Vec<_> = world
        .query::<(Entity, &Position, Option<&Velocity>)>()
        .iter()
        .map(|(entity, position, velocity)| (entity, position.0, velocity.map(|v| v.0)))
        .collect();
    found.sort_by_key(|(entity, ..)| *entity);
    assert_eq!(found, positions.collect::<Vec<_>>());

    let alone = expected
        .values()
        .filter(|expected| visible(expected.position).is_some())
        .filter(|expected| visible(expected.velocity).is_none());
    let query = world.query::<(With<Position>, Without<Velocity>)>();
    assert_eq!(query.iter().count(), alone.count());
}

#[test]
fn queries_agree_with_a_simple_model_after_random_edits() {
    let steps = if cfg!(miri) { 80 } else { 5000 };
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    let mut world = World::new();
    let mut expected: BTreeMap<Entity, Expected> = BTreeMap::new();
    let mut group = None;

    for step in 0..steps {
        let entities: Vec<_> = expected.keys().copied().collect();
        if entities.is_empty() || random.below(4) == 0 {
            expected.insert(world.spawn(()).unwrap(), Expected::default());
            continue;
        }
        let entity = entities[random.below(entities.len() as u64) as usize];
        let state = expected.get_mut(&entity).unwrap();
        let value = step as f32;
        match random.below(10) {
            0 | 1 => {
                world.insert(entity, Position(value)).unwrap();
                state.position = Some((value, state.position.is_none_or(|(_, on)| on)));
            }
            2 | 3 => {
                world.insert(entity, Velocity(value)).unwrap();
                state.velocity = Some((value, state.velocity.is_none_or(|(_, on)| on)));
            }
            4 => {
                world.remove::<Position>(entity);
                state.position = None;
            }
            5 => {
                world.remove::<Velocity>(entity);
                state.velocity = None;
            }
            6 | 7 => {
                let enabled = random.below(2) == 0;
                world.set_enabled::<Position>(entity, enabled);
                state.position = state.position.map(|(value, _)| (value, enabled));
            }
            8 => {
                world.despawn(entity);
                expected.remove(&entity);
            }
            _ => match group.take() {
                Some(group) => assert!(world.ungroup(group)),
                None => group = Some(world.group::<(Position, Velocity)>().unwrap()),
            },
        }
        if step % 10 == 0 {
            check(&world, &expected);
        }
    }
    check(&world, &expected);
}

fn grouped_world(count: u16) -> (World, Vec<Entity>) {
    let mut world = World::new();
    world.group::<(Position, Velocity)>().unwrap();
    let entities = (0..count).map(|i| {
        let entity = world.spawn(Position(f32::from(i))).unwrap();
        if i % 2 == 0 {
            world.insert(entity, Velocity(1.0)).unwrap();
        }
        entity
    });
    let entities = entities.collect();
    (world, entities)
}

#[test]
fn writes_reach_every_match() {
    let (world, entities) = grouped_world(10);
    let mut query = world.query::<(&mut Position, Option<&mut Velocity>)>();
    query.iter_mut().for_each(|(mut position, velocity)| {
        position.0 += 100.0;
        if let Some(mut velocity) = velocity {
            velocity.0 = 2.0;
        }
    });
    drop(query);
    for (i, entity) in entities.iter().enumerate() {
        assert_eq!(world.get::<Position>(*entity).unwrap().0, i as f32 + 100.0);
    }
    assert!(world.query::<&Velocity>().iter().all(|v| v.0 == 2.0));
}

#[test]
fn parallel_iteration_visits_members_and_others_once() {
    let (world, entities) = grouped_world(if cfg!(miri) { 4200 } else { 20_000 });
    let mut query = world.query::<&mut Position>();
    query.par_for_each(|mut position| position.0 += 1.0);
    drop(query);
    for (i, entity) in entities.iter().enumerate() {
        assert_eq!(world.get::<Position>(*entity).unwrap().0, i as f32 + 1.0);
    }
}

#[test]
fn change_filters_work_inside_a_group() {
    let (mut world, entities) = grouped_world(6);
    let start = world.tick();
    world.get_mut::<Position>(entities[2]).unwrap().0 = 9.0;
    world.insert(entities[1], Velocity(3.0)).unwrap();

    let query = world.query_since::<(Entity, &Velocity, Changed<Position>)>(start);
    let changed: Vec<_> = query.iter().map(|(entity, ..)| entity).collect();
    assert_eq!(changed, [entities[2]]);
    drop(query);
    let query = world.query_since::<(Entity, With<Position>, Added<Velocity>)>(start);
    let added: Vec<_> = query.iter().map(|(entity, ..)| entity).collect();
    assert_eq!(added, [entities[1]]);
}

#[test]
fn a_component_outside_the_group_still_filters() {
    let (mut world, entities) = grouped_world(6);
    for entity in [entities[0], entities[1], entities[4]] {
        world.insert(entity, Name("named".into())).unwrap();
    }
    let query = world.query::<(Entity, &Position, &Velocity, &Name)>();
    let mut found: Vec<_> = query.iter().map(|(entity, ..)| entity).collect();
    found.sort();
    assert_eq!(found, [entities[0], entities[4]]);
}

#[test]
fn a_component_belongs_to_a_single_group() {
    let mut world = World::new();
    let first = world.group::<(Position, Velocity)>().unwrap();
    let same = world.group::<(Velocity, Position)>().unwrap();
    assert_eq!(first, same);
    let conflict = Err(EcsError::GroupConflict("test.position"));
    assert_eq!(world.group::<(Position, Name)>(), conflict);

    // It was asked for twice.
    assert!(world.ungroup(first));
    assert_eq!(world.group::<(Position, Name)>(), conflict);
    assert!(world.ungroup(first));
    assert!(!world.ungroup(first));
    world.group::<(Position, Name)>().unwrap();
}

#[test]
fn group_survives_a_rebuilt_storage() {
    let (mut world, entities) = grouped_world(6);
    world.set_enabled::<Position>(entities[0], false);
    let prepared = world
        .prepare_components(&[ComponentDescriptor::of::<Position>()])
        .unwrap();
    world.commit_components(prepared);

    let query = world.query::<(Entity, &Position, &Velocity)>();
    let mut found: Vec<_> = query.iter().map(|(entity, p, _)| (entity, p.0)).collect();
    found.sort_by_key(|(entity, _)| *entity);
    assert_eq!(found, [(entities[2], 2.0), (entities[4], 4.0)]);
}
