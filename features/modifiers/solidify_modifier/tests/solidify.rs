use glam::Vec3;
use mesh_testing::{assert_ball, assert_closed, cube, grid, volume};
use modeling_types::{Modifier, Places};
use solidify_modifier::Solidify;

#[test]
fn a_flat_surface_becomes_a_plate() {
    for (thickness, offset) in [(0.5, -1.0), (0.5, 0.0), (0.5, 1.0), (-0.5, -1.0)] {
        let solidify = Solidify {
            thickness,
            offset,
            fills_rim: true,
        };
        let plate = solidify.apply(&grid(3), &Places::default()).unwrap();
        assert_ball(&plate);
        assert!((volume(&plate) - 4.5).abs() < 1e-3, "{}", volume(&plate));
        let top = plate.positions().iter().map(|it| it.y).fold(-1.0, f32::max);
        assert!((top - thickness * offset / 2.0 - 0.25).abs() < 1e-5);
    }
}

#[test]
fn the_thickness_is_the_same_around_corners() {
    let solidify = Solidify {
        thickness: 0.25,
        ..Solidify::default()
    };
    let hollow = solidify.apply(&cube(), &Places::default()).unwrap();
    assert_closed(&hollow);
    let inside = hollow.position(15);
    assert!(inside.distance(Vec3::splat(0.75)) < 1e-4, "{inside}");
}

#[test]
fn a_surface_that_would_be_too_large_is_refused() {
    let result = Solidify::default().apply(&grid(1420), &Places::default());
    assert!(result.is_err());
}
