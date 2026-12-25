mod common;

use bevy_reflect::Reflect;
use common::{Name, Position, Velocity};
use ecs::{
    Added, Changed, Component, ComponentDescriptor, EcsError, Entity, Host, With, Without, World,
};
use std::collections::BTreeMap;

/// Small generator, so that a failure can be reproduced.
struct Random(u64);

impl Random {
    /// A number below a limit.
    ///
    /// # Arguments
    ///
    /// * `limit` - The limit.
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

/// Value of a component that queries see.
///
/// # Arguments
///
/// * `component` - The value, and whether it is enabled.
fn visible(component: Option<(f32, bool)>) -> Option<f32> {
    component
        .filter(|(_, enabled)| *enabled)
        .map(|(value, _)| value)
}

/// Compares what queries find with what they should.
///
/// # Arguments
///
/// * `world` - The world.
/// * `expected` - What the world should contain.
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

/// A world whose positions and velocities are in a group. Every other entity has a
/// velocity.
///
/// # Arguments
///
/// * `count` - How many entities it has.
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
    let start = world.moment();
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

/// A group that was asked for twice has to be removed twice.
#[test]
fn a_component_belongs_to_a_single_group() {
    let mut world = World::new();
    let first = world.group::<(Position, Velocity)>().unwrap();
    let same = world.group::<(Velocity, Position)>().unwrap();
    assert_eq!(first, same);
    let conflict = Err(EcsError::GroupConflict("test.position"));
    assert_eq!(world.group::<(Position, Name)>(), conflict);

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

#[test]
fn a_component_is_listed_once_in_a_group() {
    let mut world = World::new();
    let repeated = Err(EcsError::RepeatedInGroup("test.position"));
    assert_eq!(world.group::<(Position, Position)>(), repeated);
    world.group::<(Position, Velocity)>().unwrap();
}

/// Random subsets give each group its own members, in its own order.
#[test]
fn a_query_can_read_two_groups() {
    #[derive(Component, Reflect, Default)]
    #[component(id = "test.mass")]
    struct Mass(u32);

    #[derive(Component, Reflect, Default)]
    #[component(id = "test.charge")]
    struct Charge(u32);

    let mut random = Random(0x2545_f491_4f6c_dd1d);
    let mut world = World::new();
    world.group::<(Position, Velocity)>().unwrap();
    world.group::<(Mass, Charge)>().unwrap();
    let mut expected = Vec::new();
    for i in 0..if cfg!(miri) { 30 } else { 1000 } {
        let entity = world.spawn(()).unwrap();
        let has = [0; 5].map(|_| random.below(4) > 0);
        if has[0] {
            world.insert(entity, Position(i as f32)).unwrap();
        }
        if has[1] {
            world.insert(entity, Velocity(i as f32)).unwrap();
        }
        if has[2] {
            world.insert(entity, Mass(i)).unwrap();
        }
        if has[3] {
            world.insert(entity, Charge(i)).unwrap();
        }
        if has[4] {
            world.insert(entity, Name(i.to_string())).unwrap();
        }
        if has[..4] == [true; 4] {
            expected.push((entity, i, has[4]));
        }
    }

    type Moving<'a> = (&'a Position, &'a Velocity);
    type Charged<'a> = (&'a Mass, &'a Charge);
    let query = world.query::<(Entity, Moving, Charged)>();
    let mut found = Vec::new();
    for (entity, (position, velocity), (mass, charge)) in &query {
        assert_eq!((position.0, velocity.0), (mass.0 as f32, mass.0 as f32));
        assert_eq!(charge.0, mass.0);
        found.push((entity, mass.0));
    }
    found.sort();
    let complete = expected.iter().map(|(entity, value, _)| (*entity, *value));
    assert_eq!(found, complete.collect::<Vec<_>>());

    let query = world.query::<(Entity, Moving, Charged, Option<&Name>)>();
    let named = query.iter().map(|(entity, _, (mass, _), name)| {
        assert!(name.is_none_or(|name| name.0 == mass.0.to_string()));
        (entity, mass.0, name.is_some())
    });
    let mut named: Vec<_> = named.collect();
    named.sort();
    assert_eq!(named, expected);
}
