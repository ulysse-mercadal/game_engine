use edit_mesh_types::EditMesh;
use glam::Vec3;
use mesh_testing::{ball, cube, grid, volume};
use modeling_types::{Modifier, Places};
use surface_smooth_modifier::SurfaceSmooth;

/// The mesh once the modifier is applied.
///
/// # Arguments
///
/// * `smooth` - The settings.
/// * `mesh` - The mesh before.
fn apply(smooth: &SurfaceSmooth, mesh: &EditMesh) -> EditMesh {
    smooth.apply(mesh, &Places::default()).unwrap()
}

/// The largest difference between the vertices and a ball.
///
/// # Arguments
///
/// * `mesh` - The mesh, around the center.
fn bumps(mesh: &EditMesh) -> f32 {
    let sizes = mesh.positions().iter().map(|it| it.length());
    let (low, high) = sizes.fold((f32::MAX, 0.0_f32), |(low, high), it| {
        (low.min(it), high.max(it))
    });
    high - low
}

#[test]
fn bumps_go_away_and_the_volume_stays() {
    let mut rough = ball(16);
    let places = rough.positions_mut().iter_mut().enumerate();
    places.for_each(|(index, place)| *place *= 1.0 + 0.1 * (index % 3) as f32);
    let smooth = SurfaceSmooth {
        repeat: 3,
        ..SurfaceSmooth::default()
    };
    let round = apply(&smooth, &rough);
    assert!(bumps(&round) < bumps(&rough) * 0.5, "{}", bumps(&round));
    let [before, after] = [&rough, &round].map(volume);
    assert!((after - before).abs() < before * 0.02, "{before} {after}");
    let shrinks = SurfaceSmooth {
        keeps_volume: false,
        ..smooth
    };
    assert!(volume(&apply(&shrinks, &rough)) < before);
}

#[test]
fn borders_and_axes_can_stay() {
    let mut sheet = grid(4);
    sheet.positions_mut()[12].y = 1.0;
    let flat = apply(&SurfaceSmooth::default(), &sheet);
    assert!(flat.position(12).y < 0.7, "{}", flat.position(12));
    assert_eq!(flat.position(0), sheet.position(0));
    let still = SurfaceSmooth {
        axes: [true, false, true],
        ..SurfaceSmooth::default()
    };
    let heights = |mesh: &EditMesh| mesh.positions().iter().map(|it| it.y).collect::<Vec<_>>();
    assert_eq!(heights(&apply(&still, &sheet)), heights(&sheet));
    let shrinks = SurfaceSmooth {
        border_strength: 1.0,
        ..SurfaceSmooth::default()
    };
    let corner = apply(&shrinks, &sheet).position(0);
    assert_ne!(corner, sheet.position(0));
    assert!(corner.distance(Vec3::new(2.0, 0.0, 2.0)) < 8.0_f32.sqrt());
}

#[test]
fn a_mesh_far_from_its_origin_keeps_its_volume_too() {
    let far = Vec3::new(3000.0, 500.0, -2000.0);
    let at = |mesh: &mut EditMesh, by: Vec3| {
        mesh.positions_mut().iter_mut().for_each(|it| *it += by);
    };
    let mut moved = ball(16);
    at(&mut moved, far);
    let smooth = SurfaceSmooth::default();
    let mut round = apply(&smooth, &moved);
    at(&mut round, -far);
    let [near, far] = [volume(&apply(&smooth, &ball(16))), volume(&round)];
    assert!((near - far).abs() < near * 0.01, "{near} {far}");
}

#[test]
fn a_mesh_that_is_smoothed_many_times_keeps_its_size() {
    let mut long = ball(12);
    let places = long.positions_mut().iter_mut();
    places.for_each(|place| *place *= Vec3::new(1.0, 3.0, 1.0));
    let mut thin = ball(24);
    for place in thin.positions_mut() {
        let radius = 0.3 + place.y * place.y;
        *place *= Vec3::new(radius, 3.0, radius);
    }
    let farthest = |mesh: &EditMesh| {
        let places = mesh.positions().iter();
        places.fold(0.0_f32, |far, it| far.max(it.length()))
    };
    for shape in [cube(), ball(6), long, thin] {
        for repeat in [5, 50, 100] {
            let smooth = SurfaceSmooth {
                repeat,
                ..SurfaceSmooth::default()
            };
            let round = apply(&smooth, &shape);
            let [before, after] = [&shape, &round].map(volume);
            assert!((after - before).abs() < before * 0.02, "{before} {after}");
            let [before, after] = [&shape, &round].map(farthest);
            assert!(after < before * 1.1, "{before} {after}");
        }
    }
}
