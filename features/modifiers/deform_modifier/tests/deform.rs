use deform_modifier::{Axis, Deform, Kind};
use edit_mesh_types::EditMesh;
use glam::Vec3;
use mesh_testing::{cube, volume};
use modeling_types::{Modifier, Places};
use std::f32::consts::{FRAC_PI_2, PI};

/// A cube once it is deformed.
///
/// # Arguments
///
/// * `kind` - What to do.
/// * `axis` - The axis to do it along.
/// * `angle` - The angle, in radians.
fn deformed(kind: Kind, axis: Axis, angle: f32) -> EditMesh {
    let deform = Deform {
        kind,
        axis,
        angle,
        ..Deform::default()
    };
    deform.apply(&cube(), &Places::default()).unwrap()
}

#[test]
fn a_twist_turns_the_ends() {
    for (axis, direction) in [(Axis::X, Vec3::X), (Axis::Y, Vec3::Y), (Axis::Z, Vec3::Z)] {
        let twisted = deformed(Kind::Twist, axis, FRAC_PI_2);
        for (old, new) in cube().positions().iter().zip(twisted.positions()) {
            let across = |point: &Vec3| point.reject_from(direction);
            assert!((old.dot(direction) - new.dot(direction)).abs() < 1e-5);
            assert!((across(old).angle_between(across(new)) - PI / 4.0).abs() < 1e-3);
        }
    }
}

#[test]
fn a_bend_keeps_the_length_in_the_middle() {
    let deform = Deform {
        kind: Kind::Bend,
        axis: Axis::X,
        angle: PI,
        ..Deform::default()
    };
    let points = (0..=100).map(|step| Vec3::X * (step as f32 / 50.0 - 1.0));
    let edges: Vec<_> = (0..100).map(|start| [start, start + 1]).collect();
    let line = EditMesh::new(points.collect(), &[], &edges).unwrap();
    let bent = deform.apply(&line, &Places::default()).unwrap();
    let length: f32 = bent
        .positions()
        .windows(2)
        .map(|it| it[0].distance(it[1]))
        .sum();
    assert!((length - 2.0).abs() < 1e-2);
    let ends = bent.position(0).distance(bent.position(100));
    assert!(
        (ends - 2.0 * 2.0 / PI).abs() < 1e-3,
        "half a circle: {ends}"
    );
}

#[test]
fn a_taper_makes_an_end_smaller() {
    let tapered = deformed(Kind::Taper, Axis::Y, 0.0);
    let width = |y: f32| {
        let end = tapered.positions().iter().filter(|it| it.y == y);
        end.map(|it| it.x).fold(0.0, f32::max)
    };
    assert_eq!([width(-1.0), width(1.0)], [0.75, 1.25]);
}

#[test]
fn a_stretch_makes_it_longer() {
    let stretched = deformed(Kind::Stretch, Axis::Z, 0.0);
    let far = stretched
        .positions()
        .iter()
        .map(|it| it.z)
        .fold(0.0, f32::max);
    assert_eq!(far, 1.5);
    assert!(volume(&stretched) > 8.0);
}
