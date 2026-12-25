//! What cuts a mesh along lines and planes.

use edit_mesh_types::{Domain, EditMesh, names};
use glam::{Vec2, Vec3};
use mesh_operations::*;
use mesh_testing::{all, assert_ball, assert_closed, ball, counts, cube, grid, volume};
use mesh_tools_types::Selection;
use modeling_types::Operation;

/// A line that is seen from above, or from an eye.
///
/// # Arguments
///
/// * `points` - The points of the line.
fn knife(points: &[Vec3]) -> Knife {
    Knife {
        lines: vec![KnifeLine {
            points: points.to_vec(),
        }],
        direction: Vec3::NEG_Y,
        ..Knife::default()
    }
}

/// How many edges are selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn cuts(mesh: &EditMesh) -> usize {
    Selection::of(mesh).elements(Domain::Edge).count()
}

#[test]
fn a_line_cuts_the_faces_under_it() {
    let across = knife(&[Vec3::new(-1.0, 5.0, 1.5), Vec3::new(9.0, 5.0, 1.5)]);
    let mesh = across.apply(&grid(3)).unwrap();
    assert_eq!(counts(&mesh)[2], 12);
    assert_eq!(cuts(&mesh), 3);
    let uv = mesh.values::<Vec2>(Domain::Corner, names::UV).unwrap();
    for (corner, uv) in (0..).zip(uv) {
        let place = mesh.position(mesh.corner_vertex(corner));
        assert!(uv.distance(Vec2::new(place.x, place.z)) < 1e-4);
    }
}

/// A cut turns inside of a face, and stops on the last side that it meets.
#[test]
fn a_line_turns_inside_of_a_face() {
    let points = [
        Vec3::new(0.5, 0.0, 0.0),
        Vec3::new(0.5, 0.0, 0.5),
        Vec3::new(1.0, 0.0, 0.5),
        Vec3::new(1.5, 0.0, 0.5),
    ];
    let mesh = knife(&points).apply(&grid(2)).unwrap();
    assert_eq!(cuts(&mesh), 2);
    assert_eq!(counts(&mesh), [12, 16, 5]);
}

#[test]
fn a_hole_is_cut_inside_of_a_face() {
    let corners = [[0.2, 0.2], [0.8, 0.2], [0.8, 0.8], [0.2, 0.8], [0.2, 0.2]];
    let points = corners.map(|[x, z]| Vec3::new(x, 0.0, z));
    let project = Knife {
        selects_inside: true,
        ..knife(&points)
    };
    let mesh = project.apply(&grid(1)).unwrap();
    let selection = Selection::of(&mesh);
    let faces: Vec<_> = selection.elements(Domain::Face).collect();
    assert_eq!(faces.len(), 1);
    assert!((mesh.face_area_normal(faces[0]).length() / 2.0 - 0.36).abs() < 1e-4);
}

/// The sides of a square and of a smaller one in it, in no order and at any height.
#[test]
fn outlines_cut_a_frame() {
    let square = |half: f32, height: f32| {
        let corners = [[-half, -half], [half, -half], [half, half], [-half, half]];
        let corners = corners.map(|[x, z]| Vec3::new(x, height, z));
        [3, 0, 2, 1].map(|side| KnifeLine {
            points: vec![corners[side], corners[(side + 1) % 4]],
        })
    };
    let project = Knife {
        lines: [square(0.8, -7.0), square(0.5, 4.0)].concat(),
        cuts_through: true,
        selects_inside: true,
        ..knife(&[])
    };
    let mesh = project.apply(&cube()).unwrap();
    assert_closed(&mesh);
    let faces: Vec<_> = Selection::of(&mesh).elements(Domain::Face).collect();
    let area = faces.iter().map(|face| mesh.face_area_normal(*face).length() / 2.0);
    assert!((area.sum::<f32>() - 2.0 * (1.6 * 1.6 - 1.0)).abs() < 1e-3);
}

/// Only the top is cut from above, or the bottom too if the user wants it.
#[test]
fn what_is_behind_stays_whole() {
    let across = knife(&[Vec3::new(-2.0, 3.0, 0.1), Vec3::new(2.0, 3.0, 0.1)]);
    let mesh = across.apply(&cube()).unwrap();
    assert_eq!(cuts(&mesh), 1);
    assert_closed(&mesh);
    let through = Knife {
        cuts_through: true,
        ..across.clone()
    };
    let mesh = through.apply(&cube()).unwrap();
    assert_eq!(cuts(&mesh), 4);
    assert_closed(&mesh);
    let from_eye = Knife {
        eye: Some(Vec3::new(0.0, 5.0, 0.0)),
        ..across.clone()
    };
    let mesh = from_eye.apply(&cube()).unwrap();
    assert_eq!(cuts(&mesh), 1);
    let line = Selection::of(&mesh);
    for vertex in line.elements(Domain::Vertex) {
        assert!((mesh.position(vertex).z - 0.2).abs() < 1e-4);
    }
    let away = knife(&[Vec3::new(5.0, 0.0, 0.0), Vec3::new(6.0, 0.0, 0.0)]);
    assert!(away.apply(&cube()).is_err());
    let nowhere = Knife {
        direction: Vec3::ZERO,
        ..across
    };
    assert!(nowhere.apply(&cube()).is_err());
}

#[test]
fn a_ball_stays_closed_once_it_is_cut() {
    let zigzag = [
        Vec3::new(-2.0, 2.0, 0.13),
        Vec3::new(-0.21, 2.0, -0.32),
        Vec3::new(0.17, 2.0, 0.41),
        Vec3::new(2.0, 2.0, 0.05),
    ];
    for cuts_through in [false, true] {
        let cut = Knife {
            cuts_through,
            ..knife(&zigzag)
        };
        let mesh = cut.apply(&ball(12)).unwrap();
        assert_closed(&mesh);
        assert!((volume(&mesh) - volume(&ball(12))).abs() < 1e-3);
    }
}

#[test]
fn a_plane_cuts_a_shape() {
    let half = Bisect {
        point: Vec3::new(0.0, 0.5, 0.0),
        ..Bisect::default()
    };
    let mesh = half.apply(&all(cube())).unwrap();
    assert_eq!(counts(&mesh), [12, 20, 10]);
    assert_eq!(cuts(&mesh), 4);
    let bottom = Bisect {
        fills: true,
        clears_front: true,
        ..half.clone()
    };
    let mesh = bottom.apply(&all(cube())).unwrap();
    assert_closed(&mesh);
    assert!((volume(&mesh) - 6.0).abs() < 1e-4);
    let top = Bisect {
        clears_front: false,
        clears_behind: true,
        normal: Vec3::new(0.3, 2.0, -0.4),
        ..bottom
    };
    let mesh = top.apply(&all(ball(10))).unwrap();
    assert_closed(&mesh);
    assert_ball(&mesh);
    let far = Bisect {
        point: Vec3::Y * 9.0,
        ..half.clone()
    };
    assert!(far.apply(&all(cube())).is_err());
    assert!(half.apply(&cube()).is_err());
}

/// The plane goes through vertices that are there: nothing is cut twice.
#[test]
fn a_plane_follows_the_edges_that_are_on_it() {
    let middle = Bisect::default();
    let mesh = middle.apply(&all(ball(8))).unwrap();
    assert_eq!(counts(&mesh), counts(&ball(8)));
    assert_eq!(cuts(&mesh), 16);
}
