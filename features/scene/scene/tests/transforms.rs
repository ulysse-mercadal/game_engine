use engine::Engine;
use engine_api::ecs::{ChildOf, Entity};
use glam::{Quat, Vec3};
use scene_types::{GlobalTransform, Transform};
use std::f32::consts::FRAC_PI_2;
use std::time::Duration;

fn engine() -> Engine {
    let mut engine = Engine::default();
    let plugin = (scene::ENGINE_PLUGIN.create)();
    engine.install(vec![plugin]).expect("the plugin starts");
    engine
}

fn update(engine: &mut Engine) {
    let failures = engine.update(Duration::ZERO);
    assert!(failures.is_empty(), "{failures:?}");
}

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
