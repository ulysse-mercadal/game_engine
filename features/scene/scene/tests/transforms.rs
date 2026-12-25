use engine::Engine;
use engine_api::ecs::{ChildOf, Entity, World};
use glam::{Affine3A, Quat, Vec3};
use scene_types::{GlobalTransform, Transform};
use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

fn engine() -> Engine {
    let mut engine = Engine::default();
    let plugin = (scene::ENGINE_PLUGIN.create)();
    engine.install(vec![plugin]).expect("the plugin starts");
    engine
}

/// Runs a frame, which must not fail.
///
/// # Arguments
///
/// * `engine` - The engine.
fn update(engine: &mut Engine) {
    let failures = engine.update(Duration::ZERO);
    assert!(failures.is_empty(), "{failures:?}");
}

/// Checks where an entity is in the world.
///
/// # Arguments
///
/// * `engine` - The engine.
/// * `entity` - The entity.
/// * `expected` - Where it must be.
#[track_caller]
fn assert_at(engine: &Engine, entity: Entity, expected: [f32; 3]) {
    let global = engine.world().get::<GlobalTransform>(entity);
    let position = global.expect("it has a place").position();
    let expected = Vec3::from(expected);
    assert!(
        position.abs_diff_eq(expected, 1e-5),
        "{position} instead of {expected}"
    );
}

#[test]
fn children_follow_their_parents() {
    let mut engine = engine();
    let world = engine.world_mut();
    let arm = Transform {
        translation: Vec3::X,
        rotation: Quat::from_rotation_y(FRAC_PI_2),
        scale: Vec3::splat(2.0),
    };
    let root = world.spawn(arm).unwrap();
    let child = world
        .spawn((Transform::at(Vec3::X), ChildOf(root)))
        .unwrap();
    let grandchild = world
        .spawn((Transform::at(Vec3::Y), ChildOf(child)))
        .unwrap();
    update(&mut engine);
    assert_at(&engine, child, [1.0, 0.0, -2.0]);
    assert_at(&engine, grandchild, [1.0, 2.0, -2.0]);

    let world = engine.world_mut();
    *world.get_mut::<Transform>(root).unwrap() = Transform::at(Vec3::Z);
    update(&mut engine);
    assert_at(&engine, grandchild, [1.0, 1.0, 1.0]);

    engine.world_mut().remove::<ChildOf>(child).unwrap();
    update(&mut engine);
    assert_at(&engine, grandchild, [1.0, 1.0, 0.0]);
}

#[test]
fn a_parent_without_a_place_does_not_move_its_children() {
    let mut engine = engine();
    let world = engine.world_mut();
    let folder = world.spawn(()).unwrap();
    let child = world
        .spawn((Transform::at(Vec3::X), ChildOf(folder)))
        .unwrap();
    update(&mut engine);
    assert_at(&engine, child, [1.0, 0.0, 0.0]);
}

#[test]
fn entities_older_than_the_plugin_get_a_place() {
    let mut engine = Engine::default();
    let object = engine.world_mut().spawn(Transform::at(Vec3::X)).unwrap();
    let plugin = (scene::ENGINE_PLUGIN.create)();
    engine.install(vec![plugin]).expect("the plugin starts");
    update(&mut engine);
    assert_at(&engine, object, [1.0, 0.0, 0.0]);
}

#[test]
fn an_entity_without_a_transform_is_nowhere() {
    let mut engine = engine();
    let world = engine.world_mut();
    let root = world.spawn(Transform::at(Vec3::X)).unwrap();
    let place = (Transform::at(Vec3::Y), ChildOf(root));
    let middle = world.spawn(place).unwrap();
    let place = (Transform::at(Vec3::Z), ChildOf(middle));
    let leaf = world.spawn(place).unwrap();
    update(&mut engine);
    assert_at(&engine, leaf, [1.0, 1.0, 1.0]);

    engine.world_mut().remove::<Transform>(middle).unwrap();
    update(&mut engine);
    assert!(!engine.world().has::<GlobalTransform>(middle));
    assert_at(&engine, leaf, [0.0, 0.0, 1.0]);
}

#[test]
fn an_object_looks_where_it_is_told() {
    let from = Vec3::new(1.0, 2.0, 3.0);
    for target in [Vec3::ZERO, from + Vec3::Y, from - Vec3::Y, from + Vec3::Z] {
        let place = Transform::at(from).looking_at(target);
        let affine = place.affine();
        let forward = GlobalTransform { affine }.forward();
        assert!(forward.abs_diff_eq((target - from).normalize(), 1e-5));
    }
    let still = Transform::at(from).looking_at(from);
    assert_eq!(still, Transform::at(from));
}

/// Where an entity should be, computed from nothing.
///
/// # Arguments
///
/// * `world` - The world.
/// * `entity` - The entity.
fn expected_place(world: &World, entity: Entity) -> Option<Affine3A> {
    let places = world.query::<(&Transform, Option<&ChildOf>)>();
    let (place, parent) = places.get(entity)?;
    let parent = parent.and_then(|parent| expected_place(world, parent.0));
    Some(parent.unwrap_or_default() * place.affine())
}

/// One of the changes moves a parent and its child at once.
#[test]
fn every_change_reaches_the_places() {
    type Step = fn(&mut World, &[Entity]);
    let steps: [Step; 13] = [
        |world, all| world.get_mut::<Transform>(all[0]).unwrap().translation.x = 3.0,
        |world, all| world.get_mut::<Transform>(all[2]).unwrap().translation.y = 5.0,
        |world, all| {
            for entity in [all[2], all[1]] {
                world.get_mut::<Transform>(entity).unwrap().translation.z += 2.0;
            }
        },
        |world, all| _ = world.insert(all[3], ChildOf(all[0])).unwrap(),
        |world, all| _ = world.set_enabled::<ChildOf>(all[3], false),
        |world, all| _ = world.set_enabled::<ChildOf>(all[3], true),
        |world, all| _ = world.remove::<Transform>(all[1]).unwrap(),
        |world, all| _ = world.insert(all[1], Transform::at(Vec3::ONE)).unwrap(),
        |world, all| _ = world.set_enabled::<Transform>(all[1], false),
        |world, all| _ = world.set_enabled::<Transform>(all[1], true),
        |world, all| _ = world.remove::<GlobalTransform>(all[2]).unwrap(),
        |world, all| *world.get_mut::<GlobalTransform>(all[2]).unwrap() = Default::default(),
        |world, all| _ = world.remove::<ChildOf>(all[2]).unwrap(),
    ];
    let mut engine = engine();
    let world = engine.world_mut();
    let mut all = vec![world.spawn(Transform::at(Vec3::X)).unwrap()];
    for _ in 0..3 {
        let parent = ChildOf(*all.last().unwrap());
        all.push(world.spawn((Transform::at(Vec3::X), parent)).unwrap());
    }
    update(&mut engine);
    for (index, step) in steps.iter().enumerate() {
        step(engine.world_mut(), &all);
        update(&mut engine);
        for entity in &all {
            let place = engine.world().get::<GlobalTransform>(*entity);
            let place = place.map(|place| place.affine);
            let expected = expected_place(engine.world(), *entity);
            let is_right = match (place, expected) {
                (Some(place), Some(expected)) => place.abs_diff_eq(expected, 1e-5),
                (place, expected) => place == expected,
            };
            assert!(is_right, "after the step {index}: {place:?}, {expected:?}");
        }
    }
}
