use edit_mesh_types::{Domain, EditMesh, LARGEST, Topology};
use glam::Vec3;
use mesh_testing::{assert_ball, assert_closed, volume};
use modeling_types::{Modifier, Places};
use screw_modifier::{Axis, Screw};
use std::f32::consts::{PI, TAU};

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
    assert!((volume(&cylinder) - PI * 2.0).abs() < 0.01);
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
fn what_turns_looks_outside_whatever_the_way() {
    let places = [
        Vec3::new(2.0, 1.0, 0.0),
        Vec3::new(3.0, 1.0, 0.5),
        Vec3::new(2.5, 2.0, 1.0),
    ];
    let drawn = line(&places, &[[0, 1], [1, 2], [0, 2]]);
    let face = |corners: Vec<u32>| EditMesh::new(places.to_vec(), &[corners], &[]).unwrap();
    for outline in [drawn, face(vec![0, 1, 2]), face(vec![2, 1, 0])] {
        for axis in [Axis::X, Axis::Y, Axis::Z] {
            for angle in [TAU, -TAU] {
                let screw = Screw {
                    axis,
                    angle,
                    ..Screw::default()
                };
                let ring = screw.apply(&outline, &Places::default()).unwrap();
                assert_closed(&ring);
                assert!(volume(&ring) > 0.0, "{axis:?} {angle}");
            }
        }
    }
}

#[test]
fn a_line_that_leaves_another_one_does_not_turn_its_faces() {
    let places = [
        Vec3::X,
        Vec3::new(2.0, 0.0, 0.0),
        Vec3::new(2.0, 1.0, 0.0),
        Vec3::new(1.0, 1.0, 0.0),
        Vec3::new(1.0, 2.0, 1.0),
    ];
    let edges = [[0, 1], [1, 2], [2, 3], [3, 0], [3, 4]];
    let turned = Screw::default().apply(&line(&places, &edges), &Places::default());
    let turned = turned.unwrap();
    let topology = Topology::new(&turned);
    for edge in 0..turned.count(Domain::Edge) as u32 {
        if let [one, other] = topology.edge_corners(edge) {
            assert_ne!(turned.corner_vertex(*one), turned.corner_vertex(*other));
        }
    }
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
