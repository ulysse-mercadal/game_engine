use edit_mesh_types::{Domain, EditMesh, Weight, Weights};
use engine_api::ecs::World;
use glam::{Affine3A, Vec3};
use mesh_testing::{assert_ball, cube, volume};
use mesh_tools_types::keep_faces;
use mirror_modifier::Mirror;
use modeling_types::{Modifier, Places};

/// The cube without its left side.
///
/// # Arguments
///
/// * `x` - Where its open side is.
fn half(x: f32) -> EditMesh {
    let mut half = keep_faces(&cube(), |face| face != 4);
    for position in half.positions_mut() {
        position.x += 1.0 + x;
    }
    half
}

#[test]
fn two_halves_make_a_whole() {
    let whole = Mirror::default().apply(&half(0.0), &Places::default());
    let whole = whole.unwrap();
    assert_ball(&whole);
    assert_eq!(whole.count(Domain::Vertex), 12);
    assert!((volume(&whole) - 16.0).abs() < 1e-4);
}

#[test]
fn halves_that_are_apart_stay_so() {
    let mirror = Mirror::default();
    let apart = mirror.apply(&half(0.1), &Places::default()).unwrap();
    assert_eq!(apart.count(Domain::Vertex), 16);
    let near = Mirror {
        merge_distance: Some(0.3),
        ..mirror.clone()
    };
    let near = near.apply(&half(0.1), &Places::default()).unwrap();
    assert_ball(&near);
    let never = Mirror {
        merge_distance: None,
        ..mirror
    };
    let never = never.apply(&half(0.0), &Places::default()).unwrap();
    assert_eq!(never.count(Domain::Vertex), 16);
}

#[test]
fn several_axes_make_more_copies() {
    let mirror = Mirror {
        y: true,
        z: true,
        ..Mirror::default()
    };
    let mut far = cube();
    far.positions_mut()
        .iter_mut()
        .for_each(|it| *it += Vec3::splat(3.0));
    let all = mirror.apply(&far, &Places::default()).unwrap();
    assert_eq!(all.count(Domain::Face), 6 * 8);
    assert!((volume(&all) - 64.0).abs() < 1e-3, "no copy is inside out");
}

#[test]
fn an_object_can_be_the_middle() {
    let object = World::new().spawn(()).unwrap();
    let mirror = Mirror {
        object: Some(object),
        ..Mirror::default()
    };
    let place = Affine3A::from_translation(Vec3::X * 5.0);
    let places = Places::default().with(object, place);
    let copied = mirror.apply(&cube(), &places).unwrap();
    let highest = copied.positions().iter().map(|it| it.x).fold(0.0, f32::max);
    assert!((highest - 11.0).abs() < 1e-4);
    let flat = Places::default().with(object, Affine3A::from_scale(Vec3::ZERO));
    assert!(mirror.apply(&cube(), &flat).is_err());
}

#[test]
fn the_reflection_follows_the_bones_of_the_other_side() {
    let mut half = half(0.0);
    let count = half.count(Domain::Vertex) as u32;
    let weight = Weight {
        group: 0,
        value: 1.0,
    };
    let weights = vec![vec![weight]; count as usize];
    let weights = Weights::new(vec!["Hand.L".to_owned()], weights).unwrap();
    half.set_weights(weights).unwrap();
    let whole = Mirror::default().apply(&half, &Places::default()).unwrap();
    let weights = whole.weights();
    assert_eq!(weights.groups(), ["Hand.L", "Hand.R"]);
    for vertex in 0..whole.count(Domain::Vertex) as u32 {
        let expected = match whole.position(vertex).x {
            x if x.abs() < 1e-4 => [0.5, 0.5],
            _ if vertex < count => [1.0, 0.0],
            _ => [0.0, 1.0],
        };
        let found = [0, 1].map(|group| weights.value(vertex, group));
        assert_eq!(found, expected, "{vertex}");
    }
    let same = Mirror {
        swaps_sides: false,
        ..Mirror::default()
    };
    let same = same.apply(&half, &Places::default()).unwrap();
    assert_eq!(same.weights().groups(), ["Hand.L"]);
}

/// Each axis doubles the mesh.
#[test]
fn reflections_that_would_be_too_large_are_refused() {
    let mirror = Mirror {
        y: true,
        z: true,
        ..Mirror::default()
    };
    let result = mirror.apply(&mesh_testing::grid(750), &Places::default());
    assert!(result.is_err());
}
