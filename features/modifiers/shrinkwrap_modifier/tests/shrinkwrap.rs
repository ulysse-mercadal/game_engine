use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::Entity;
use glam::{Affine3A, Vec3};
use mesh_testing::{ball, cube, mesh};
use modeling_types::{Modifier, Places};
use shrinkwrap_modifier::{Method, Shrinkwrap, Side};
use std::sync::Arc;

/// Where points go, with a target.
///
/// # Arguments
///
/// * `settings` - The modifier, without its object.
/// * `target` - The surface.
/// * `points` - The vertices.
fn moved(settings: Shrinkwrap, target: EditMesh, points: &[[f32; 3]]) -> Vec<Vec3> {
    let object = Entity::new(1, 0);
    let wrap = Shrinkwrap {
        object: Some(object),
        ..settings
    };
    let places = Places::default().with(object, Affine3A::IDENTITY);
    let places = places.with_mesh(object, Arc::new(target));
    let result = wrap.apply(&mesh(points, &[], &[]), &places).unwrap();
    result.positions().to_vec()
}

#[test]
fn vertices_go_to_the_closest_place() {
    let points = [[3.0, 0.5, 0.0], [0.2, 0.9, 0.1], [2.0, 2.0, 0.0]];
    let on_cube = moved(Shrinkwrap::default(), cube(), &points);
    let expected = [[1.0, 0.5, 0.0], [0.2, 1.0, 0.1], [1.0, 1.0, 0.0]];
    for (place, expected) in on_cube.iter().zip(expected) {
        assert!(place.distance(expected.into()) < 1e-5, "{place}");
    }
}

#[test]
fn each_side_chooses_who_moves() {
    let points = [[0.0, 3.0, 0.0], [0.0, 0.9, 0.0], [0.0, 1.0, 0.0]];
    let heights = |side| {
        let settings = Shrinkwrap {
            side,
            distance: 0.25,
            ..Shrinkwrap::default()
        };
        let places = moved(settings, cube(), &points);
        [places[0].y, places[1].y, places[2].y]
    };
    assert_eq!(heights(Side::Same), [1.25, 0.75, 1.25]);
    assert_eq!(heights(Side::Above), [1.25; 3]);
    assert_eq!(heights(Side::Outside), [3.0, 1.25, 1.25]);
    assert_eq!(heights(Side::Inside), [0.75; 3]);
}

#[test]
fn an_axis_only_moves_what_faces_the_surface() {
    let settings = Shrinkwrap {
        method: Method::Y,
        farthest: Some(3.0),
        ..Shrinkwrap::default()
    };
    let points = [[0.5, 2.0, 0.5], [2.0, 2.0, 0.0], [0.0, 9.0, 0.0]];
    let places = moved(settings, cube(), &points);
    assert!(places[0].distance(Vec3::new(0.5, 1.0, 0.5)) < 1e-5);
    assert_eq!(
        places[1..],
        points[1..]
            .iter()
            .map(|it| Vec3::from(*it))
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_ball_grows_to_the_ball_around_it() {
    let object = Entity::new(1, 0);
    let wrap = Shrinkwrap {
        object: Some(object),
        method: Method::Normals,
        ..Shrinkwrap::default()
    };
    let places = Places::default().with(object, Affine3A::from_scale(Vec3::splat(2.0)));
    let places = places.with_mesh(object, Arc::new(ball(32)));
    let grown = wrap.apply(&ball(12), &places).unwrap();
    for place in grown.positions() {
        assert!((place.length() - 2.0).abs() < 0.03, "{place}");
    }
}

#[test]
fn hidden_faces_of_the_target_are_still_there() {
    let mut target = cube();
    let hidden = target.values_mut::<bool>(Domain::Face, names::HIDDEN);
    hidden.fill(true);
    let ends = moved(Shrinkwrap::default(), target, &[[0.2, 3.0, 0.1]]);
    assert!(
        ends[0].distance(Vec3::new(0.2, 1.0, 0.1)) < 1e-5,
        "{}",
        ends[0]
    );
}
