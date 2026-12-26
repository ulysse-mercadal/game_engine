use edit_mesh_types::Domain;
use glam::{Affine3A, Mat3, Vec2, Vec3};
use mesh_testing::ball;
use sculpt_types::{Area, Outline, SculptCamera, SculptSymmetry};

/// Someone who looks at the origin from a place along Z.
///
/// # Arguments
///
/// * `distance` - How far they are.
/// * `is_flat` - Without perspective.
fn camera(distance: f32, is_flat: bool) -> SculptCamera {
    SculptCamera {
        to_eye: Affine3A::from_translation(Vec3::NEG_Z * distance),
        is_flat,
    }
}

/// A square around a place of the screen.
///
/// # Arguments
///
/// * `center` - Its middle.
/// * `half` - Half of its side.
fn square(center: Vec2, half: f32) -> Outline {
    let corners = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
    let corners = corners.map(|corner| center + Vec2::from(corner) * half);
    Outline::Loop(corners.to_vec())
}

/// A line without an end, whose right side counts.
///
/// # Arguments
///
/// * `start` - A point of the line.
/// * `end` - Another one.
fn line(start: Vec2, end: Vec2) -> Outline {
    Outline::Line {
        ends: [start, end],
        is_limited: false,
    }
}

#[test]
fn an_outline_goes_through_the_mesh_and_gets_wider_with_perspective() {
    let place = |x: f32, z: f32| Vec3::new(x, 0.0, z);
    let near = Area::new(
        square(Vec2::ZERO, 0.5),
        camera(4.0, false),
        &SculptSymmetry::NONE,
    );
    for (place, is_in) in [
        (place(1.4, 1.0), true),
        (place(1.6, 1.0), false),
        (place(2.4, -1.0), true),
        (place(2.6, -1.0), false),
        (place(0.0, 5.0), false),
    ] {
        assert_eq!(near.contains(place, Vec3::ZERO), is_in, "{place}");
    }
    let flat = Area::new(
        square(Vec2::ZERO, 0.5),
        camera(4.0, true),
        &SculptSymmetry::NONE,
    );
    for z in [-3.0, 1.0, 9.0] {
        assert!(flat.contains(place(0.4, z), Vec3::ZERO));
        assert!(!flat.contains(place(0.6, z), Vec3::ZERO));
    }
}

#[test]
fn what_is_out_and_what_looks_away_can_count() {
    let outline = square(Vec2::ZERO, 0.5);
    let mut area = Area::new(outline, camera(4.0, false), &SculptSymmetry::NONE);
    area.is_front_only = true;
    assert!(area.contains(Vec3::Z, Vec3::Z));
    assert!(!area.contains(Vec3::NEG_Z, Vec3::NEG_Z));
    area.is_outside = true;
    assert!(!area.contains(Vec3::Z, Vec3::Z));
    assert!(area.contains(Vec3::X * 5.0, Vec3::Z));
}

#[test]
fn the_same_is_done_on_each_side() {
    let symmetry = SculptSymmetry {
        mirror: [true, false, false],
        ..SculptSymmetry::NONE
    };
    let outline = square(Vec2::new(0.5, 0.0), 0.2);
    let area = Area::new(outline, camera(1.0, true), &symmetry);
    let places = [0.5, -0.5, 0.0].map(|x| area.contains(Vec3::X * x, Vec3::ZERO));
    assert_eq!(places, [true, true, false]);
    let mut outside = area;
    outside.is_outside = true;
    let places = [0.5, -0.5, 0.0].map(|x| outside.contains(Vec3::X * x, Vec3::ZERO));
    assert_eq!(places, [false, false, true]);
}

#[test]
fn the_right_side_of_a_line_counts_and_lays_on_it() {
    let mesh = ball(16);
    for is_flat in [true, false] {
        let turned = Mat3::from_rotation_y(0.7) * Mat3::from_rotation_x(0.4);
        let camera = SculptCamera {
            to_eye: camera(4.0, is_flat).to_eye * Affine3A::from_mat3(turned),
            is_flat,
        };
        let scale = if is_flat { 1.0 } else { 0.25 };
        let ends = [Vec2::new(-1.0, 0.2) * scale, Vec2::new(1.0, 0.4) * scale];
        let area = Area::new(line(ends[0], ends[1]), camera, &SculptSymmetry::NONE);
        let mut count = 0;
        for vertex in 0..mesh.count(Domain::Vertex) as u32 {
            let place = mesh.position(vertex);
            let laid = area.flatten(place, Vec3::ZERO);
            assert_eq!(area.contains(place, Vec3::ZERO), laid != place);
            let on_screen = |place: Vec3| {
                let seen = camera.to_eye.transform_point3(place);
                let far = if is_flat { 1.0 } else { -seen.z };
                seen.truncate() / far - ends[0]
            };
            let way = ends[1] - ends[0];
            if laid == place {
                assert!(way.perp_dot(on_screen(place)) >= -1e-4);
                continue;
            }
            assert!(way.perp_dot(on_screen(place)) < 0.0);
            assert!(way.perp_dot(on_screen(laid)).abs() < 1e-3);
            count += 1;
        }
        assert!(count > 0);
    }
}

#[test]
fn a_line_can_stop_at_its_ends() {
    let outline = Outline::Line {
        ends: [Vec2::ZERO, Vec2::X],
        is_limited: true,
    };
    let area = Area::new(outline, camera(1.0, true), &SculptSymmetry::NONE);
    let inside = |x: f32, y: f32| area.contains(Vec3::new(x, y, 0.0), Vec3::ZERO);
    assert!(inside(0.5, -1.0) && !inside(0.5, 1.0));
    assert!(!inside(-0.5, -1.0) && !inside(1.5, -1.0));
}
