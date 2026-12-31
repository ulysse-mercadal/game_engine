use array_modifier::Array;
use edit_mesh_types::Domain;
use engine_api::ecs::World;
use glam::{Affine3A, Quat, Vec3};
use mesh_testing::{cube, volume};
use modeling_types::{Modifier, Places};

#[test]
fn copies_follow_each_other() {
    let array = Array {
        count: 3,
        constant_offset: Some(Vec3::X),
        ..Array::default()
    };
    let copies = array.apply(&cube(), &Places::default()).unwrap();
    assert_eq!(copies.count(Domain::Vertex), 24);
    assert!((volume(&copies) - 24.0).abs() < 1e-3);
    let right = copies.positions().iter().map(|it| it.x).fold(0.0, f32::max);
    assert_eq!(right, 7.0);
}

#[test]
fn copies_that_touch_can_be_merged() {
    let array = Array {
        count: 4,
        merge_distance: Some(0.001),
        ..Array::default()
    };
    let copies = array.apply(&cube(), &Places::default()).unwrap();
    assert_eq!(copies.count(Domain::Vertex), 8 + 3 * 4);
}

#[test]
fn copies_can_turn_around() {
    let object = World::new().spawn(()).unwrap();
    let array = Array {
        count: 4,
        relative_offset: None,
        object: Some(object),
        ..Array::default()
    };
    let turn = Affine3A::from_rotation_translation(Quat::from_rotation_y(1.0), Vec3::Y);
    let places = Places::default().with(object, turn);
    let copies = array.apply(&cube(), &places).unwrap();
    let expected = turn * turn * turn;
    let expected = expected.transform_point3(cube().position(5));
    assert!(copies.position(29).distance(expected) < 1e-4);
}

#[test]
fn too_many_copies_are_refused() {
    let array = Array {
        count: u32::MAX,
        ..Array::default()
    };
    assert!(array.apply(&cube(), &Places::default()).is_err());
}

/// The object that the copies follow is mirrored, so every other copy is too.
#[test]
fn copies_in_a_mirror_still_look_outside() {
    let object = World::new().spawn(()).unwrap();
    let array = Array {
        count: 2,
        relative_offset: None,
        constant_offset: Some(Vec3::X * 4.0),
        object: Some(object),
        ..Array::default()
    };
    let mirror = Affine3A::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    let places = Places::default().with(object, mirror);
    let copies = array.apply(&cube(), &places).unwrap();
    let volume = volume(&copies);
    assert!((volume - 16.0).abs() < 1e-3, "{volume}");
}
