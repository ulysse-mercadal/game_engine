use edit_mesh_types::{Domain, EditMesh, Weight, Weights};
use glam::Vec3;
use mesh_testing::{ball, cube, grid};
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

/// The volume inside of a mesh, with its faces cut as they are drawn.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn volume(mesh: &EditMesh) -> f32 {
    let faces = 0..mesh.count(Domain::Face) as u32;
    let volumes = faces.map(|face| {
        let vertices: Vec<_> = mesh.face(face).vertices().collect();
        let triangles = mesh.face_triangles(face).into_iter();
        let volumes = triangles.map(|corners| {
            let from = mesh.position(0);
            let [a, b, c] = corners.map(|corner| mesh.position(vertices[corner]) - from);
            a.dot(b.cross(c)) / 6.0
        });
        volumes.sum::<f32>()
    });
    volumes.sum()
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
            assert!(after < before * 1.15, "{before} {after}");
        }
    }
}

#[test]
fn a_rough_shape_stays_whole_at_any_strength() {
    let farthest = |mesh: &EditMesh| {
        let places = mesh.positions().iter();
        places.fold(0.0_f32, |far, it| far.max(it.length()))
    };
    let mut seed = 9_u32;
    let mut shift = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as f32 / 65_535.0 * 0.2 - 0.1
    };
    for shape in [cube(), ball(6)].into_iter().cycle().take(20) {
        let mut rough = shape;
        let places = rough.positions_mut().iter_mut();
        places.for_each(|place| *place += Vec3::new(shift(), shift(), shift()));
        for (strength, repeat) in [1.0, 5.0, 100.0]
            .into_iter()
            .flat_map(|it| [1, 5, 20, 100].map(|n| (it, n)))
        {
            let smooth = SurfaceSmooth {
                strength,
                repeat,
                ..SurfaceSmooth::default()
            };
            let made = apply(&smooth, &rough);
            assert_ne!(made, rough);
            let [before, after] = [&rough, &made].map(volume);
            assert!(
                (after - before).abs() < before * 0.02,
                "{strength} {repeat}: {before} {after}"
            );
            let [before, after] = [&rough, &made].map(farthest);
            assert!(
                after < before * 1.3,
                "{strength} {repeat}: {before} {after}"
            );
        }
    }
}

#[test]
fn vertices_out_of_the_group_stay_while_the_volume_does() {
    let mut mesh = ball(12);
    let weight = Weight {
        group: 0,
        value: 1.0,
    };
    let is_top = mesh.positions().iter().map(|it| it.y > 0.0);
    let weights = is_top.map(|is_top| if is_top { vec![weight] } else { Vec::new() });
    let weights = Weights::new(vec!["top".to_owned()], weights.collect()).unwrap();
    mesh.set_weights(weights).unwrap();
    let smooth = SurfaceSmooth {
        strength: 5.0,
        repeat: 5,
        group: "top".to_owned(),
        ..SurfaceSmooth::default()
    };
    let made = apply(&smooth, &mesh);
    let places = mesh.positions().iter().zip(made.positions());
    let mut below = places.filter(|(before, _)| before.y <= 0.0);
    assert!(below.all(|(before, after)| before == after));
    let [before, after] = [&mesh, &made].map(volume);
    assert!((after - before).abs() < before * 0.001, "{before} {after}");
}

/// The shape gets thinner, but cannot get shorter.
#[test]
fn the_volume_stays_when_an_axis_cannot_change() {
    let mut long = ball(16);
    for (index, place) in long.positions_mut().iter_mut().enumerate() {
        let bump = 1.0 + 0.1 * (index % 3) as f32;
        *place *= Vec3::new(bump, bump, 5.0);
    }
    for axes in [[true, true, false], [true, false, false], [false; 3]] {
        let smooth = SurfaceSmooth {
            strength: 5.0,
            repeat: 5,
            axes,
            ..SurfaceSmooth::default()
        };
        let made = apply(&smooth, &long);
        let [before, after] = [&long, &made].map(volume);
        let change = (after - before).abs() / before;
        assert!(change < 0.005, "{axes:?}: {before} {after}");
        for axis in (0..3).filter(|axis| !axes[*axis]) {
            let mut places = long.positions().iter().zip(made.positions());
            assert!(places.all(|(old, new)| old[axis] == new[axis]));
        }
    }
}
