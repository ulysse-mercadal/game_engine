//! Compares the ECS to bevy_ecs, the reference named in the design document.

use bevy_reflect::Reflect;
use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use ecs::{Component, Host, World};
use std::hint::black_box;

const ENTITIES: usize = 100_000;

#[derive(Component, Reflect, Default, Clone, Copy)]
#[component(id = "bench.position")]
struct Position([f32; 3]);

#[derive(Component, Reflect, Default, Clone, Copy)]
#[component(id = "bench.velocity")]
struct Velocity([f32; 3]);

/// The same components for bevy_ecs. Its derive uses the same attribute name, so
/// a type cannot derive both.
mod bevy {
    use bevy_ecs::prelude::Component;
    pub use bevy_ecs::prelude::World;

    #[derive(Component, Default, Clone, Copy)]
    pub struct Position(pub [f32; 3]);

    #[derive(Component, Default, Clone, Copy)]
    pub struct Velocity(pub [f32; 3]);

    #[derive(Component, Default)]
    pub struct Selected(#[expect(dead_code)] pub u32);
}

/// Moves a position by one step of a velocity.
///
/// # Arguments
///
/// * `position` - The position to change.
/// * `velocity` - The velocity.
fn integrate(position: &mut [f32; 3], velocity: &[f32; 3]) {
    for (position, velocity) in position.iter_mut().zip(velocity) {
        *position += velocity * 0.016;
    }
}

/// A world whose entities all have a position and a velocity, stored in the same order.
///
/// # Arguments
///
/// * `entities` - How many entities it has.
fn world(entities: usize) -> World {
    let mut world = World::new();
    for _ in 0..entities {
        world
            .spawn((Position::default(), Velocity([1.0; 3])))
            .expect("both components can be registered");
    }
    world
}

/// Same content, but the two storages are in opposite orders.
///
/// # Arguments
///
/// * `entities` - How many entities it has.
fn unordered_world(entities: usize) -> World {
    let mut world = World::new();
    let spawned: Vec<_> = (0..entities)
        .map(|_| world.spawn(Position::default()).expect("valid component"))
        .collect();
    for entity in spawned.into_iter().rev() {
        world
            .insert(entity, Velocity([1.0; 3]))
            .expect("the entity is alive");
    }
    world
}

/// The storages start in opposite orders, the group puts them back together.
///
/// # Arguments
///
/// * `entities` - How many entities it has.
fn grouped_world(entities: usize) -> World {
    let mut world = unordered_world(entities);
    world
        .group::<(Position, Velocity)>()
        .expect("neither component has a group");
    world
}

/// The same content as [`world`], in Bevy.
///
/// # Arguments
///
/// * `entities` - How many entities it has.
fn bevy_world(entities: usize) -> bevy::World {
    let mut world = bevy::World::new();
    world.spawn_batch((0..entities).map(|_| (bevy::Position::default(), bevy::Velocity([1.0; 3]))));
    world
}

/// Changes a component of every entity from another one.
///
/// # Arguments
///
/// * `c` - What measures the functions.
fn iterate(c: &mut Criterion) {
    let mut group = c.benchmark_group("iterate_2_components");
    for (name, world) in [
        ("ecs", world(ENTITIES)),
        ("ecs_unordered", unordered_world(ENTITIES)),
        ("ecs_group", grouped_world(ENTITIES)),
    ] {
        group.bench_function(name, |b| {
            b.iter(|| {
                let mut query = world.query::<(&mut Position, &Velocity)>();
                query
                    .iter_mut()
                    .for_each(|(mut position, velocity)| integrate(&mut position.0, &velocity.0));
            });
        });
    }
    let parallel = world(ENTITIES);
    group.bench_function("ecs_parallel", |b| {
        b.iter(|| {
            let mut query = parallel.query::<(&mut Position, &Velocity)>();
            query.par_for_each(|(mut position, velocity)| integrate(&mut position.0, &velocity.0));
        });
    });
    let mut world = bevy_world(ENTITIES);
    let mut query = world.query::<(&mut bevy::Position, &bevy::Velocity)>();
    group.bench_function("bevy", |b| {
        b.iter(|| {
            query
                .iter_mut(&mut world)
                .for_each(|(mut position, velocity)| integrate(&mut position.0, &velocity.0));
        });
    });
    group.finish();
}

/// Plain `for` loops, which advance one entity at a time.
///
/// # Arguments
///
/// * `c` - What measures the functions.
fn iterate_by_step(c: &mut Criterion) {
    let mut group = c.benchmark_group("for_loop");
    for (name, world) in [
        ("ecs", world(ENTITIES)),
        ("ecs_group", grouped_world(ENTITIES)),
    ] {
        group.bench_function(format!("{name}_1_component"), |b| {
            b.iter(|| {
                for mut position in &mut world.query::<&mut Position>() {
                    position.0[0] += 1.0;
                }
            });
        });
        group.bench_function(format!("{name}_2_components"), |b| {
            b.iter(|| {
                for (mut position, velocity) in &mut world.query::<(&mut Position, &Velocity)>() {
                    integrate(&mut position.0, &velocity.0);
                }
            });
        });
    }
    group.finish();
}

/// Adds a component to every entity, then removes it.
///
/// # Arguments
///
/// * `c` - What measures the functions.
fn add_remove(c: &mut Criterion) {
    #[derive(Component, Reflect, Default)]
    #[component(id = "bench.selected")]
    struct Selected(u32);

    const EDITED: usize = 10_000;
    let mut group = c.benchmark_group("add_remove_10k");
    let mut ours = world(EDITED);
    let entities: Vec<_> = ours.entities().collect();
    group.bench_function("ecs", |b| {
        b.iter(|| {
            for entity in &entities {
                let _ = ours.insert(*entity, Selected(1));
            }
            for entity in &entities {
                black_box(ours.remove::<Selected>(*entity));
            }
        });
    });
    let mut world = bevy::World::new();
    let entities: Vec<_> = (0..EDITED)
        .map(|_| {
            world
                .spawn((bevy::Position::default(), bevy::Velocity::default()))
                .id()
        })
        .collect();
    group.bench_function("bevy", |b| {
        b.iter(|| {
            for entity in &entities {
                world.entity_mut(*entity).insert(bevy::Selected(1));
            }
            for entity in &entities {
                black_box(world.entity_mut(*entity).take::<bevy::Selected>());
            }
        });
    });
    group.finish();
}

/// Creates a world and its entities.
///
/// # Arguments
///
/// * `c` - What measures the functions.
fn spawn(c: &mut Criterion) {
    let mut group = c.benchmark_group("spawn_100k");
    group.bench_function("ecs", |b| {
        b.iter_batched(|| (), |()| world(ENTITIES), BatchSize::LargeInput);
    });
    group.bench_function("bevy", |b| {
        b.iter_batched(|| (), |()| bevy_world(ENTITIES), BatchSize::LargeInput);
    });
    group.finish();
}

criterion_group!(benches, iterate, iterate_by_step, add_remove, spawn);
criterion_main!(benches);
