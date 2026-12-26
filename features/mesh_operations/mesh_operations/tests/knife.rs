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
        lines: vec![DrawnLine {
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

/// The sides of a square, and of a smaller one that turns the other way in it, in no order and at any
/// height.
#[test]
fn outlines_cut_a_frame() {
    let square = |half: f32, height: f32, order: [usize; 2]| {
        let corners = [[-half, -half], [half, -half], [half, half], [-half, half]];
        let corners = corners.map(|[x, z]| Vec3::new(x, height, z));
        [3, 0, 2, 1].map(|side| DrawnLine {
            points: order.map(|end| corners[(side + end) % 4]).to_vec(),
        })
    };
    let project = Knife {
        lines: [square(0.8, -7.0, [0, 1]), square(0.5, 4.0, [1, 0])].concat(),
        cuts_through: true,
        selects_inside: true,
        ..knife(&[])
    };
    let mesh = project.apply(&cube()).unwrap();
    assert_closed(&mesh);
    let faces: Vec<_> = Selection::of(&mesh).elements(Domain::Face).collect();
    let area = faces
        .iter()
        .map(|face| mesh.face_area_normal(*face).length() / 2.0);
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

/// Only the front of a cube is seen from there.
#[test]
fn a_plane_leaves_what_is_hidden() {
    let seen = Bisect {
        point: Vec3::new(0.0, 0.5, 0.0),
        seen_from: Some(SeenFrom {
            eye: Some(Vec3::Z * 9.0),
            ..SeenFrom::default()
        }),
        ..Bisect::default()
    };
    let mesh = seen.apply(&all(cube())).unwrap();
    assert_closed(&mesh);
    assert_eq!(counts(&mesh), [10, 15, 7]);
    let from_afar = Bisect {
        seen_from: Some(SeenFrom {
            eye: None,
            direction: Vec3::new(-1.0, 0.0, -1.0),
        }),
        ..seen.clone()
    };
    assert_eq!(cuts(&from_afar.apply(&all(cube())).unwrap()), 2);
    for whole in [
        Bisect {
            cuts_through: true,
            ..seen.clone()
        },
        Bisect {
            fills: true,
            ..seen.clone()
        },
    ] {
        assert_eq!(cuts(&whole.apply(&all(cube())).unwrap()), 4);
    }
    let nowhere = Bisect {
        seen_from: Some(SeenFrom::default()),
        ..seen
    };
    assert!(nowhere.apply(&all(cube())).is_err());
}

/// Nothing is behind the gap of a U: the line of the back only goes through its arms, which are hidden.
#[test]
fn a_plane_leaves_what_is_behind_a_gap() {
    let around = [
        [0, 0],
        [3, 0],
        [3, 3],
        [2, 3],
        [2, 1],
        [1, 1],
        [1, 3],
        [0, 3],
    ];
    let around = around.map(|[x, y]| Vec3::new(x as f32, y as f32, 0.0));
    let flat = EditMesh::new(around.to_vec(), &[(0..8).collect()], &[]).unwrap();
    let offset = Vec3::Z * 0.5;
    let solid = Extrude {
        offset,
        ..Extrude::default()
    }
    .apply(&all(flat))
    .unwrap();
    let seen = Bisect {
        point: Vec3::Y * 2.0,
        seen_from: Some(SeenFrom {
            eye: None,
            direction: Vec3::new(1e-7, 0.0, -1.0),
        }),
        ..Bisect::default()
    };
    let mesh = seen.apply(&all(solid)).unwrap();
    let is_behind = |vertex: u32| mesh.position(vertex).z == 0.0;
    let vertices = 0..mesh.count(Domain::Vertex) as u32;
    assert_eq!(vertices.filter(|it| is_behind(*it)).count(), 8);
}

/// The plane goes through vertices that are there: nothing is cut twice.
#[test]
fn a_plane_follows_the_edges_that_are_on_it() {
    let middle = Bisect::default();
    let mesh = middle.apply(&all(ball(8))).unwrap();
    assert_eq!(counts(&mesh), counts(&ball(8)));
    assert_eq!(cuts(&mesh), 16);
}

/// A square with a corner that is a little higher.
fn uneven() -> EditMesh {
    let mut mesh = grid(1);
    mesh.positions_mut()[3].y = 0.01;
    mesh
}

#[test]
fn a_line_turns_inside_of_a_face_that_is_not_flat() {
    let corners = [[0.2, 0.2], [0.8, 0.2], [0.8, 0.8], [0.2, 0.8], [0.2, 0.2]];
    let points = corners.map(|[x, z]| Vec3::new(x, 1.0, z));
    let mesh = knife(&points).apply(&uneven()).unwrap();
    assert_eq!(
        counts(&mesh),
        counts(&knife(&points).apply(&grid(1)).unwrap())
    );
    let zigzag = [[-1.0, 0.3], [0.5, 0.6], [2.0, 0.3]].map(|[x, z]| Vec3::new(x, 1.0, z));
    assert_eq!(cuts(&knife(&zigzag).apply(&uneven()).unwrap()), 2);
}

/// The user stands on a large floor, and cuts a hole in front of them.
#[test]
fn a_face_that_goes_behind_the_eye_is_cut() {
    let mut mesh = grid(1);
    for place in mesh.positions_mut() {
        *place *= 10.0;
    }
    let corners = [[4.0, 2.0], [6.0, 2.0], [6.0, 4.0], [4.0, 4.0], [4.0, 2.0]];
    for height in [30.0, 1.5] {
        let cut = Knife {
            eye: Some(Vec3::new(5.0, height, 5.0)),
            ..knife(&corners.map(|[x, z]| Vec3::new(x, 0.0, z)))
        };
        assert_eq!(cuts(&cut.apply(&mesh).unwrap()), 4);
    }
}

#[test]
fn outlines_that_overlap_are_filled_together() {
    let square = |low: f32| {
        let high = low + 0.5;
        let corners = [
            [low, low],
            [high, low],
            [high, high],
            [low, high],
            [low, low],
        ];
        DrawnLine {
            points: corners.map(|[x, z]| Vec3::new(x, 0.0, z)).to_vec(),
        }
    };
    let project = Knife {
        lines: vec![square(0.1), square(0.4)],
        selects_inside: true,
        ..knife(&[])
    };
    let mesh = project.apply(&grid(1)).unwrap();
    let faces: Vec<_> = Selection::of(&mesh).elements(Domain::Face).collect();
    let area = faces
        .iter()
        .map(|face| mesh.face_area_normal(*face).length() / 2.0);
    assert!((area.sum::<f32>() - 0.46).abs() < 1e-4);
    let nothing = Knife {
        lines: Vec::new(),
        ..project
    };
    assert!(nothing.apply(&grid(1)).is_err());
}

/// A plane cuts a pipe with a thick wall: its end is a frame.
#[test]
fn a_hollow_shape_is_filled_around_its_hole() {
    let hollow = Knife {
        lines: vec![DrawnLine {
            points: [
                [-0.5, -0.5],
                [0.5, -0.5],
                [0.5, 0.5],
                [-0.5, 0.5],
                [-0.5, -0.5],
            ]
            .map(|[x, z]| Vec3::new(x, 0.0, z))
            .to_vec(),
        }],
        cuts_through: true,
        selects_inside: true,
        ..knife(&[])
    };
    let cut = hollow.apply(&cube()).unwrap();
    let pipe = Bridge::default().apply(&cut).unwrap();
    assert_closed(&pipe);
    assert!((volume(&pipe) - 6.0).abs() < 1e-3);
    let half = Bisect {
        fills: true,
        clears_front: true,
        ..Bisect::default()
    };
    let mesh = half.apply(&all(pipe.clone())).unwrap();
    assert_closed(&mesh);
    let looks_up = |face: &u32| mesh.face_center(*face).y.abs() < 1e-4;
    let caps = (0..mesh.count(Domain::Face) as u32).filter(looks_up);
    let area: f32 = caps.map(|face| mesh.face_area_normal(face).y / 2.0).sum();
    assert!((area - 3.0).abs() < 1e-3, "{area}");
    let inside = Bisect {
        clears_front: false,
        ..half
    };
    let whole = inside.apply(&all(cube())).unwrap();
    assert_eq!(counts(&whole), [12, 20, 11]);
}

#[test]
fn a_plane_that_only_touches_leaves_nothing_there() {
    let touch = Bisect {
        point: Vec3::Y,
        clears_behind: true,
        ..Bisect::default()
    };
    let mesh = touch.apply(&all(ball(8)));
    assert!(mesh.is_err() || counts(&mesh.unwrap()) == [0, 0, 0]);
}

/// Lines in all directions, seen from everywhere, never open a shape nor change its volume.
#[test]
fn no_line_opens_a_shape() {
    let number = |seed: u32| (seed as f32 * 12.9898).sin() * 1.5;
    let point = |seed: u32| Vec3::from_array([0, 1, 2].map(|axis| number(seed * 3 + axis)));
    for (round, shape) in (0..90).zip([cube(), ball(7), ball(16)].iter().cycle()) {
        let points: Vec<_> = (0..5).map(|index| point(round * 7 + index)).collect();
        let cut = Knife {
            eye: (round % 2 == 0).then(|| point(round * 7 + 5) * 3.0),
            direction: point(round * 7 + 6),
            cuts_through: round % 3 == 0,
            ..knife(&points)
        };
        let Ok(mesh) = cut.apply(shape) else {
            continue;
        };
        assert_closed(&mesh);
        assert!((volume(&mesh) - volume(shape)).abs() < 1e-3, "{round}");
    }
}
