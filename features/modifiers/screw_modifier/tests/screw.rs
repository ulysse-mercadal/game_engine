use edit_mesh_types::{Domain, EditMesh, LARGEST};
use glam::Vec3;
use mesh_testing::{assert_ball, assert_closed, volume};
use modeling_types::{Modifier, Places};
use screw_modifier::Screw;
use std::f32::consts::PI;

/// A line. Its edges do not have to be in order.
///
/// # Arguments
///
/// * `points` - The place of each vertex.
/// * `edges` - The ends of each edge.
fn line(points: &[Vec3], edges: &[[u32; 2]]) -> EditMesh {
    EditMesh::new(points.to_vec(), &[], edges).unwrap()
}

#[test]
fn a_line_becomes_a_cylinder() {
    let points = [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 2.0, 0.0), Vec3::Y * 2.0];
    let line = line(&points, &[[2, 3], [0, 1], [1, 2]]);
    let screw = Screw {
        steps: 200,
        ..Screw::default()
    };
    let cylinder = screw.apply(&line, &Places::default()).unwrap();
    assert_ball(&cylinder);
    assert_eq!(cylinder.count(Domain::Vertex), 2 + 400);
    assert!((volume(&cylinder).abs() - PI * 2.0).abs() < 0.01);
    let other = Screw {
        flips: true,
        ..screw
    };
    let other = other.apply(&line, &Places::default()).unwrap();
    assert!((volume(&other) + volume(&cylinder)).abs() < 1e-3);
}

#[test]
fn an_outline_becomes_a_ring_or_a_spring() {
    let square = [
        Vec3::X,
        Vec3::X * 2.0,
        Vec3::new(2.0, 1.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
    ];
    let square = EditMesh::new(square.to_vec(), &[vec![0, 1, 2, 3]], &[]).unwrap();
    let ring = Screw::default().apply(&square, &Places::default()).unwrap();
    assert_closed(&ring);
    let spring = Screw {
        height: 2.0,
        ..Screw::default()
    };
    let spring = spring.apply(&square, &Places::default()).unwrap();
    assert_eq!(spring.count(Domain::Vertex), 17 * 4);
    let highest = spring.positions().iter().map(|it| it.y).fold(0.0, f32::max);
    assert!((highest - 3.0).abs() < 1e-5);
}

#[test]
fn too_many_steps_of_nothing_are_refused() {
    let screw = Screw {
        steps: LARGEST as u32 + 1,
        ..Screw::default()
    };
    let nothing = EditMesh::default();
    assert!(screw.apply(&nothing, &Places::default()).is_err());
    assert!(Screw::default().apply(&nothing, &Places::default()).is_ok());
}
