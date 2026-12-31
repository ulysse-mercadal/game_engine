use edit_mesh_types::{Domain, EditMesh, names};
use glam::{Vec2, Vec3, Vec4};
use mesh_quads_types::{QuadError, QuadSettings, squared};
use mesh_testing::{assert_ball, assert_closed, ball, cube, grid, mesh, volume};
use mesh_tools_types::{MeshRays, keep_faces};
use std::f32::consts::{FRAC_PI_4, TAU};

/// Keeps the sharp edges.
///
/// # Arguments
///
/// * `count` - How many faces to make.
fn to(count: usize) -> QuadSettings {
    QuadSettings {
        count,
        sharp: Some(FRAC_PI_4),
        mirror: [false; 3],
        seed: 0,
    }
}

/// How many of the vertices do not have four faces around them, as a part of all of them.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn uneven(mesh: &EditMesh) -> f32 {
    let mut counts = vec![0; mesh.count(Domain::Vertex)];
    for vertex in mesh.faces().flat_map(|face| face.vertices()) {
        counts[vertex as usize] += 1;
    }
    let uneven = counts.iter().filter(|count| **count != 4).count();
    uneven as f32 / counts.len() as f32
}

/// Checks that all the faces have four sides, and that there are about as many as wanted.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `count` - How many are wanted.
fn assert_squares(mesh: &EditMesh, count: usize) {
    assert!(mesh.faces().all(|face| face.len() == 4));
    let share = mesh.count(Domain::Face) as f32 / count as f32;
    assert!((0.8..1.25).contains(&share), "{share}");
}

#[test]
fn a_ball_gets_regular_squares() {
    let shape = ball(48);
    for count in [500, 4000] {
        let squares = squared(&shape, &to(count)).unwrap();
        assert_ball(&squares);
        assert_squares(&squares, count);
        assert!(uneven(&squares) < 0.1, "{}", uneven(&squares));
        assert!((volume(&squares) / volume(&shape) - 1.0).abs() < 0.03);
        let lengths = squares.positions().iter().map(|place| place.length());
        assert!(lengths.fold(f32::MAX, f32::min) > 0.99);
    }
}

#[test]
fn sharp_edges_stay() {
    let squares = squared(&cube(), &to(1000)).unwrap();
    assert_ball(&squares);
    assert_squares(&squares, 1000);
    assert!((volume(&squares) - 8.0).abs() < 1e-3);
    let round = QuadSettings {
        sharp: None,
        ..to(1000)
    };
    let round = squared(&cube(), &round).unwrap();
    assert_closed(&round);
    assert!(volume(&round) < 7.99);
}

/// Goes around the Y axis.
///
/// # Arguments
///
/// * `count` - In how many steps.
/// * `outline` - What turns: how far from the axis each point is, and how high. It is closed.
fn around(count: usize, outline: &[Vec2]) -> EditMesh {
    let places = (0..count).flat_map(|step| {
        let turn = Vec2::from_angle(TAU * step as f32 / count as f32);
        let places = outline.iter();
        places.map(move |it| Vec3::new(it.x * turn.x, it.y, it.x * turn.y))
    });
    let points = outline.len();
    let vertex = |step: usize, point: usize| (step % count * points + point % points) as u32;
    let faces = (0..count).flat_map(|step| {
        (0..points).map(move |point| {
            let next = [vertex(step + 1, point + 1), vertex(step + 1, point)];
            vec![
                vertex(step, point),
                vertex(step, point + 1),
                next[0],
                next[1],
            ]
        })
    });
    EditMesh::new(places.collect(), &faces.collect::<Vec<_>>(), &[]).unwrap()
}

/// Several meshes in one.
///
/// # Arguments
///
/// * `parts` - The meshes, with where each one goes and its size.
fn together(parts: &[(EditMesh, Vec3, f32)]) -> EditMesh {
    let mut places = Vec::new();
    let mut faces = Vec::new();
    for (part, place, size) in parts {
        let first = places.len() as u32;
        places.extend(part.positions().iter().map(|it| *it * *size + *place));
        let all = part.faces();
        faces.extend(all.map(|face| face.vertices().map(|it| it + first).collect::<Vec<_>>()));
    }
    EditMesh::new(places, &faces, &[]).unwrap()
}

/// Checks that no face looks inside, and that the volume did not change much.
///
/// # Arguments
///
/// * `squares` - The new faces.
/// * `shape` - What they cover.
fn assert_covers(squares: &EditMesh, shape: &EditMesh) {
    assert_closed(squares);
    let share = volume(squares) / volume(shape);
    assert!((share - 1.0).abs() < 0.05, "{share}");
    let rays = MeshRays::whole(shape);
    for face in 0..squares.count(Domain::Face) as u32 {
        let nearest = rays.nearest(squares.face_center(face), f32::MAX).unwrap();
        let normal = shape.face_area_normal(nearest.face);
        assert!(squares.face_area_normal(face).dot(normal) >= 0.0);
    }
}

#[test]
fn round_sharp_edges_and_holes_stay() {
    let washer = [[0.5, -0.1], [0.5, 0.1], [1.0, 0.1], [1.0, -0.1]].map(Vec2::from);
    let circle = (0..24).map(|step| Vec2::from_angle(TAU * step as f32 / 24.0) * 0.3 + Vec2::X);
    let shapes = [around(48, &washer), around(48, &circle.collect::<Vec<_>>())];
    for shape in shapes {
        let squares = squared(&shape, &to(2000)).unwrap();
        assert_covers(&squares, &shape);
        assert_squares(&squares, 2000);
        let count = |domain| squares.count(domain) as i32;
        let holes = count(Domain::Vertex) - count(Domain::Edge) + count(Domain::Face);
        assert_eq!(holes, 0);
    }
}

#[test]
fn small_parts_keep_their_shape() {
    let shape = together(&[
        (ball(24), Vec3::ZERO, 1.0),
        (cube(), Vec3::X * 3.0, 0.03),
        (ball(12), Vec3::X * 1.1, 0.04),
    ]);
    for count in [200, 2000] {
        let squares = squared(&shape, &to(count)).unwrap();
        assert_covers(&squares, &shape);
        for (place, wanted) in [(3.0, volume(&cube()) * 0.03_f32.powi(3)), (1.1, 2.6e-4)] {
            let is_near = |vertex: u32| (squares.position(vertex).x - place).abs() < 0.05;
            let part = keep_faces(&squares, |face| squares.face(face).vertices().all(is_near));
            let share = volume(&part) / wanted;
            assert!((0.5..1.1).contains(&share), "{share}");
        }
    }
}

/// Nearly all of its edges are sharp.
#[test]
fn a_rough_surface_has_as_many_faces_as_wanted() {
    let mut rough = ball(120);
    let mut number = 1_u32;
    for place in rough.positions_mut() {
        number = number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *place *= 1.0 + 0.03 * ((number >> 16) as f32 / 65536.0 - 0.5);
    }
    let squares = squared(&rough, &to(2000)).unwrap();
    assert_ball(&squares);
    assert_squares(&squares, 2000);
}

#[test]
fn the_size_of_the_shape_changes_nothing() {
    for size in [1e-4, 1e6] {
        let mut shape = cube();
        shape.positions_mut().iter_mut().for_each(|it| *it *= size);
        let squares = squared(&shape, &to(1000)).unwrap();
        assert_squares(&squares, 1000);
        assert!((volume(&squares) / volume(&shape) - 1.0).abs() < 1e-3);
    }
}

#[test]
fn borders_stay() {
    let squares = squared(&grid(10), &to(400)).unwrap();
    assert_squares(&squares, 400);
    let faces = 0..squares.count(Domain::Face) as u32;
    let area = faces.map(|face| squares.face_area_normal(face).length());
    assert!((area.sum::<f32>() / 2.0 - 100.0).abs() < 0.01);
}

#[test]
fn values_follow() {
    let mut shape = ball(24);
    let places = shape.positions().to_vec();
    let mask = shape.values_mut::<f32>(Domain::Vertex, names::MASK);
    for (mask, place) in mask.iter_mut().zip(&places) {
        *mask = place.y.max(0.0);
    }
    let groups = (0..shape.count(Domain::Face) as u32).map(|face| shape.face_center(face));
    let groups: Vec<_> = groups.map(|center| i32::from(center.x > 0.0)).collect();
    shape
        .values_mut::<i32>(Domain::Face, names::GROUP)
        .copy_from_slice(&groups);
    let squares = squared(&shape, &to(2000)).unwrap();
    let mask = squares.values::<f32>(Domain::Vertex, names::MASK).unwrap();
    for (mask, place) in mask.iter().zip(squares.positions()) {
        assert!((mask - place.y.max(0.0)).abs() < 0.05);
    }
    let groups = squares.values::<i32>(Domain::Face, names::GROUP).unwrap();
    for (face, group) in (0..).zip(groups) {
        let x = squares.face_center(face).x;
        assert!(x.abs() < 0.1 || (x > 0.0) == (*group == 1));
    }
}

#[test]
fn the_same_settings_give_the_same_squares() {
    let shape = ball(24);
    let first = squared(&shape, &to(800)).unwrap();
    assert!(first == squared(&shape, &to(800)).unwrap());
    let other = QuadSettings { seed: 1, ..to(800) };
    assert!(first != squared(&shape, &other).unwrap());
}

/// Thinner than a square, with several parts, and with a single face.
#[test]
fn small_shapes_do_not_break_it() {
    let mut thin = ball(24);
    for place in thin.positions_mut() {
        *place *= Vec3::new(0.02, 1.0, 0.02);
    }
    for count in [1, 40, 1000] {
        assert_closed(&squared(&thin, &to(count)).unwrap());
        assert_closed(&squared(&cube(), &to(count)).unwrap());
        let alone = mesh(
            &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
            &[&[0, 1, 2]],
            &[],
        );
        let squares = squared(&alone, &to(count)).unwrap();
        assert!(squares.count(Domain::Face) >= 3);
    }
}

#[test]
fn what_cannot_be_made_again_says_why() {
    let points = [
        [0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0],
        [-1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    let three = mesh(&points, &[&[0, 1, 2], &[1, 0, 3], &[0, 1, 4]], &[]);
    let both = mesh(&points, &[&[0, 1, 2], &[2, 1, 0]], &[]);
    let empty = mesh(&points, &[], &[[0, 1]]);
    let message = |error: Result<EditMesh, QuadError>| error.unwrap_err().to_string();
    assert!(message(squared(&three, &to(100))).contains("more than two faces"));
    assert!(message(squared(&both, &to(100))).contains("more than two faces"));
    assert!(message(squared(&empty, &to(100))).contains("no surface"));
    assert!(message(squared(&cube(), &to(10_000_000))).contains("too many"));
}

/// Tells how long it takes for a dense mesh.
#[test]
#[ignore = "only tells how long it takes"]
fn time() {
    let shape = ball(500);
    for count in [4000, 100_000] {
        let start = std::time::Instant::now();
        let squares = squared(&shape, &to(count)).unwrap();
        let faces = squares.count(Domain::Face);
        println!("{faces}: {:?}, {}", start.elapsed(), uneven(&squares));
    }
}

#[test]
fn a_very_thin_strip_does_not_have_many_more_faces() {
    let mut strip = grid(1);
    for place in strip.positions_mut() {
        place.x *= 100.0;
        place.z *= 0.01;
    }
    let made = squared(&strip, &to(1000)).unwrap();
    let count = made.count(Domain::Face);
    assert!((500..2500).contains(&count), "{count}");
}

#[test]
fn the_colors_of_corners_stay() {
    let red = Vec4::new(1.0, 0.0, 0.0, 1.0);
    let mut cube = cube();
    cube.values_mut::<Vec4>(Domain::Corner, names::COLOR)
        .fill(red);
    let squares = squared(&cube, &to(200)).unwrap();
    let paint = squares.paint().unwrap();
    for corner in 0..squares.count(Domain::Corner) as u32 {
        let color = paint.at(corner, squares.corner_vertex(corner));
        assert!(color.distance(red) < 1e-4, "{color}");
    }
}

/// Each closed part has some faces, however few are wanted.
#[test]
fn many_parts_cannot_make_too_many_faces() {
    const SIDE: usize = 20;
    let cubes = (0..SIDE.pow(3)).map(|index| {
        let place = [index % SIDE, index / SIDE % SIDE, index / SIDE.pow(2)];
        (cube(), Vec3::from(place.map(|it| it as f32 * 3.0)), 0.5)
    });
    let cubes = together(&cubes.collect::<Vec<_>>());
    let settings = QuadSettings {
        sharp: None,
        ..to(4000)
    };
    let refused = squared(&cubes, &settings).map(|it| it.count(Domain::Face));
    assert_eq!(
        refused.map_err(|it| it.to_string()),
        Err("there are too many faces".to_owned())
    );
}
