//! Operations that put vertices on a shape, a point or a grid.

use edit_mesh_types::{Domain, EditMesh, names};
use glam::{Affine3A, Mat3, Quat, Vec3};
use mesh_operations::*;
use mesh_testing::{all, assert_ball, ball, cube, grid, mesh, select};
use mesh_tools_types::{Fade, pick};
use modeling_types::{ObjectSpace, Operation};
use std::f32::consts::{PI, TAU};

/// Checks that two points are at the same place, or almost.
///
/// # Arguments
///
/// * `a` - A point.
/// * `b` - The other one.
fn assert_near(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 1e-3, "{a} is not {b}");
}

/// A line of edges without faces.
///
/// # Arguments
///
/// * `points` - The points of the line.
/// * `is_closed` - Whether it comes back to the first point.
fn line(points: &[Vec3], is_closed: bool) -> EditMesh {
    let count = points.len() as u32;
    let edges = (0..count - u32::from(!is_closed)).map(|index| [index, (index + 1) % count]);
    let points: Vec<_> = points.iter().map(|point| point.to_array()).collect();
    all(mesh(&points, &[], &edges.collect::<Vec<_>>()))
}

/// How far each vertex of a line is from the next one.
///
/// # Arguments
///
/// * `mesh` - The line.
fn steps(mesh: &EditMesh) -> Vec<f32> {
    let ends = mesh.edges().iter();
    let ends = ends.map(|ends| ends.map(|end| mesh.position(end)));
    ends.map(|[a, b]| a.distance(b)).collect()
}

/// The grid of 5 squares with its inside moved up and down.
fn waves() -> EditMesh {
    let mut waves = grid(5);
    for place in waves.positions_mut() {
        place.y = (place.x * 1.7).sin() * (place.z * 1.3).cos();
    }
    waves
}

#[test]
fn a_border_of_faces_becomes_a_circle_and_the_inside_follows() {
    let inside = |vertex: u32| (1..=3).contains(&(vertex % 5)) && (5..20).contains(&vertex);
    let square = select(grid(4), Domain::Vertex, inside);
    let round = ToCircle::default().apply(&square).unwrap();
    let center = Vec3::new(2.0, 0.0, 2.0);
    let border = [6, 7, 8, 11, 13, 16, 17, 18];
    let distances = border.map(|vertex| round.position(vertex).distance(center));
    let radius = (4.0 + 4.0 * 2.0_f32.sqrt()) / 8.0;
    assert!(distances.iter().all(|it| (it - radius).abs() < 1e-3));
    let side = round.position(6).distance(round.position(7));
    let other = round.position(7).distance(round.position(8));
    assert!((side - other).abs() < 1e-3);
    assert_near(round.position(12), center);
    assert_eq!(round.position(0), Vec3::ZERO);
    let large = ToCircle {
        radius: 1.5,
        is_even: false,
        ..ToCircle::default()
    };
    let large = large.apply(&square).unwrap();
    assert!((large.position(7).distance(center) - 1.5).abs() < 1e-3);
}

#[test]
fn a_circle_stays_on_its_side_of_the_plane_and_can_be_halfway() {
    let ball = ball(8);
    let whole = ToCircle::default().apply(&all(ball.clone()));
    assert!(whole.is_err());
    let points = [
        Vec3::new(2.0, 0.1, 0.0),
        Vec3::new(0.0, -0.1, 1.0),
        Vec3::new(-2.0, 0.1, 0.0),
        Vec3::new(0.0, -0.1, -1.0),
    ];
    let bent = line(&points, true);
    let circle = |is_flat, strength| ToCircle {
        is_flat,
        strength,
        ..ToCircle::default()
    };
    let kept = circle(false, 1.0).apply(&bent).unwrap();
    assert_near(kept.position(0), Vec3::new(1.5, 0.1, 0.0));
    let flat = circle(true, 1.0).apply(&bent).unwrap();
    assert_near(flat.position(1), Vec3::new(0.0, 0.0, 1.5));
    let halfway = circle(true, 0.5).apply(&bent).unwrap();
    assert_near(halfway.position(0), Vec3::new(1.75, 0.05, 0.0));
    assert!(ToCircle::default().apply(&line(&points, false)).is_err());
}

#[test]
fn vertices_go_on_a_plane() {
    let turn = Quat::from_rotation_x(0.6);
    let mut tilted = grid(4);
    for (index, place) in (0..).zip(tilted.positions_mut()) {
        let height = if index % 2 == 0 { 0.01 } else { -0.01 };
        *place = turn * (*place + Vec3::Y * height);
    }
    let flat = Flatten::default().apply(&all(tilted.clone())).unwrap();
    let normal = turn * Vec3::Y;
    let heights = flat.positions().iter().map(|place| place.dot(normal));
    let heights: Vec<_> = heights.collect();
    assert!(heights.iter().all(|it| (it - heights[0]).abs() < 1e-3));
    let towards = Flatten {
        along: FlattenAlong::View,
        view: Mat3::from_cols(Vec3::X, Vec3::NEG_Z, Vec3::Y),
        ..Flatten::default()
    };
    let seen = towards.apply(&all(tilted.clone())).unwrap();
    for (new, old) in seen.positions().iter().zip(tilted.positions()) {
        assert_near(*new, Vec3::new(old.x, new.y, old.z));
        assert!((new.y - seen.position(0).y).abs() < 1e-4);
    }
    let faces = Flatten {
        along: FlattenAlong::Normal,
        ..Flatten::default()
    };
    let level = faces.apply(&all(waves())).unwrap();
    assert!(level.positions().iter().all(|place| place.is_finite()));
    let twice = grid(2).joined(&grid(2), Affine3A::from_translation(Vec3::Y * 3.0));
    let apart = Flatten {
        each_part: true,
        ..Flatten::default()
    };
    let same = apart.apply(&all(twice.clone())).unwrap();
    for (new, old) in same.positions().iter().zip(twice.positions()) {
        assert_near(*new, *old);
    }
}

#[test]
fn vertices_of_a_line_get_the_same_distance() {
    let corner = [
        Vec3::ZERO,
        Vec3::X * 0.5,
        Vec3::X * 3.0,
        Vec3::new(3.0, 0.0, 1.0),
    ];
    let straight = SpaceLoops {
        is_round: false,
        ..SpaceLoops::default()
    };
    let even = straight.apply(&line(&corner, false)).unwrap();
    assert_near(even.position(0), corner[0]);
    assert_near(even.position(1), Vec3::X * 4.0 / 3.0);
    assert_near(even.position(3), corner[3]);
    let angles = [0.0, 0.3, 1.5, 2.0, 3.5, 4.0, 5.0, 5.9];
    let points = angles.map(|angle: f32| Vec3::new(angle.cos(), 0.0, angle.sin()));
    let round = SpaceLoops::default().apply(&line(&points, true)).unwrap();
    let steps = steps(&round);
    let mean = steps.iter().sum::<f32>() / 8.0;
    assert!(steps.iter().all(|step| (step - mean).abs() < 0.03 * mean));
    let distances = round.positions().iter().map(|place| place.length());
    assert!({ distances }.all(|it| (it - 1.0).abs() < 0.05));
    let same = [Vec3::ONE; 3];
    let nothing = SpaceLoops::default().apply(&line(&same, true)).unwrap();
    assert!(nothing.positions().iter().all(|place| *place == Vec3::ONE));
}

#[test]
fn a_relaxed_line_is_smoother_and_keeps_its_ends() {
    let points = (0_u8..9).map(|index| {
        let height = if index % 2 == 0 { 0.2 } else { -0.2 };
        Vec3::new(f32::from(index), height, 0.0)
    });
    let points: Vec<_> = points.collect();
    let rough = |mesh: &EditMesh| {
        let places = mesh.positions().windows(3);
        let bends = places.map(|it| (it[0] + it[2] - it[1] * 2.0).length());
        bends.sum::<f32>()
    };
    for is_round in [false, true] {
        for is_even in [false, true] {
            let relax = RelaxLoops {
                repeat: 5,
                is_round,
                is_even,
            };
            let zigzag = line(&points, false);
            let smooth = relax.apply(&zigzag).unwrap();
            assert!(rough(&smooth) < rough(&zigzag) / 4.0);
            assert_near(smooth.position(0), points[0]);
            assert_near(smooth.position(8), points[8]);
        }
    }
    let vertices = select(grid(3), Domain::Vertex, |vertex| vertex == 5);
    assert!(RelaxLoops::default().apply(&vertices).is_err());
    let whole = RelaxLoops::default().apply(&all(ball(8))).unwrap();
    assert_ball(&whole);
}

#[test]
fn lines_bend_between_selected_vertices() {
    let mut arch = grid(6);
    for vertex in 21..28 {
        arch.positions_mut()[vertex].y = 2.0;
    }
    let known = [1, 3, 5].map(|row| row * 7..row * 7 + 7);
    let rows = select(arch, Domain::Vertex, |vertex| {
        known.iter().any(|row| row.contains(&vertex))
    });
    let bent = CurveLoops::default().apply(&rows).unwrap();
    assert_eq!(bent.position(23), rows.position(23));
    assert_eq!(bent.position(9), rows.position(9));
    let [before, after] = [16, 30].map(|vertex| bent.position(vertex));
    assert!(before.y > 0.9 && before.y < 2.0, "{before}");
    assert!((before.y - after.y).abs() < 1e-4);
    assert_eq!(bent.position(2), rows.position(2));
    let points = (0_u8..8).map(|index| {
        let angle = f32::from(index) * TAU / 8.0;
        Vec3::new(angle.cos(), 0.0, angle.sin())
    });
    let ring = line(&points.collect::<Vec<_>>(), true);
    let two = select(ring.clone(), Domain::Vertex, |vertex| {
        [7, 2].contains(&vertex)
    });
    let shorter = CurveLoops::default().apply(&two).unwrap();
    for vertex in [2, 3, 4, 5, 6, 7] {
        assert_eq!(shorter.position(vertex), ring.position(vertex));
    }
    assert_ne!(shorter.position(0), ring.position(0));
    let three = select(ring.clone(), Domain::Vertex, |vertex| {
        [0, 3, 5].contains(&vertex)
    });
    let round = CurveLoops::default().apply(&three).unwrap();
    assert!((1..8).all(|vertex| round.position(vertex).distance(ring.position(vertex)) < 0.4));
    let near = select(ring.clone(), Domain::Vertex, |vertex| {
        [0, 1, 3].contains(&vertex)
    });
    let near = CurveLoops::default().apply(&near).unwrap();
    for vertex in [0, 1, 3, 4, 5, 6, 7] {
        assert_eq!(near.position(vertex), ring.position(vertex));
    }
    let one = select(ring, Domain::Vertex, |vertex| vertex == 1);
    assert!(CurveLoops::default().apply(&one).is_err());
}

#[test]
fn a_line_does_not_bend_what_is_hidden() {
    let ends = |vertex: u32| [12, 16].contains(&vertex);
    let mut hidden = select(waves(), Domain::Vertex, ends);
    let edges = hidden.edges().to_vec();
    for (is_hidden, ends) in hidden
        .values_mut::<bool>(Domain::Edge, names::HIDDEN)
        .iter_mut()
        .zip(edges)
    {
        *is_hidden = ends.contains(&14);
    }
    assert!(CurveLoops::default().apply(&hidden).is_err());
    hidden.remove_values(Domain::Edge, names::HIDDEN);
    assert!(CurveLoops::default().apply(&hidden).is_ok());
}

#[test]
fn patches_that_touch_become_a_circle_each() {
    let squares = select(grid(6), Domain::Face, |face| {
        let [row, column] = [face / 6, face % 6];
        row < 3 && column < 3 || row >= 3 && column >= 3
    });
    let round = ToCircle::default().apply(&squares).unwrap();
    let corner = round.position(24);
    assert_near(round.position(8) + round.position(40), corner * 2.0);
    let alone = select(grid(6), Domain::Face, |face| face / 6 < 3 && face % 6 < 3);
    let alone = ToCircle::default().apply(&alone).unwrap();
    for vertex in [1, 2, 7, 14, 22, 23] {
        assert_near(round.position(vertex), alone.position(vertex));
    }
}

#[test]
fn what_is_inside_of_a_circle_moves_as_what_is_around() {
    let square = all(grid(8));
    let round = ToCircle::default().apply(&square).unwrap();
    let center = Vec3::new(4.0, 0.0, 4.0);
    let turned = |vertex: u32| 80 - vertex;
    for vertex in 0..81 {
        let sum = round.position(vertex) + round.position(turned(vertex));
        assert_near(sum, center * 2.0);
    }
    let far = |step: u32| round.position((4 - step) * 10).distance(center);
    assert!(far(1) + 0.3 < far(2) && far(2) + 0.3 < far(3) && far(3) + 0.3 < far(4));
    assert!(far(3) < 3.0 * 2.0_f32.sqrt() - 0.1);
}

#[test]
fn the_rows_of_a_tube_follow_both_of_its_ends() {
    const SIDES: u32 = 6;
    let place = |vertex: u32| {
        let angle = (vertex % SIDES) as f32 * TAU / SIDES as f32;
        let height = (vertex / SIDES) as f32;
        [angle.cos() * 2.0, height, angle.sin()]
    };
    let faces = (0..SIDES * 4).map(|face| {
        let next = face / SIDES * SIDES + (face + 1) % SIDES;
        vec![face, next, next + SIDES, face + SIDES]
    });
    let faces: Vec<_> = faces.collect();
    let faces: Vec<_> = faces.iter().map(Vec::as_slice).collect();
    let points: Vec<_> = (0..SIDES * 5).map(place).collect();
    let tube = all(mesh(&points, &faces, &[]));
    let round = ToCircle::default().apply(&tube).unwrap();
    for vertex in 0..SIDES * 5 {
        let mirrored = SIDES * (4 - vertex / SIDES) + vertex % SIDES;
        let [moved, other] =
            [vertex, mirrored].map(|vertex| round.position(vertex) - tube.position(vertex));
        assert_near(moved, other);
        assert!(moved.y.abs() < 1e-3);
    }
    for row in 0..5 {
        let end = round.position(row * SIDES);
        assert!(end.x > 1.5 && end.x < 1.9, "{end}");
    }
}

#[test]
fn a_closed_line_with_a_tail_is_closed() {
    let points = [
        [2.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [-2.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        [4.0, 0.0, 0.0],
    ];
    for first in 0..4 {
        let ring = (0..4).map(|index| [(first + index) % 4, (first + index + 1) % 4]);
        let edges: Vec<_> = ring.chain([[0, 4]]).collect();
        let tailed = all(mesh(&points, &[], &edges));
        let round = ToCircle::default().apply(&tailed).unwrap();
        assert_near(round.position(0), Vec3::X * 1.5);
        assert_near(round.position(4), Vec3::X * 3.5);
    }
}

/// Every way to relax a line.
fn ways_to_relax() -> impl Iterator<Item = RelaxLoops> {
    let ways = [(false, false), (false, true), (true, false), (true, true)];
    let ways = ways
        .into_iter()
        .flat_map(|way| [1, 5, 20, 100].map(|repeat| (repeat, way)));
    ways.map(|(repeat, (is_round, is_even))| RelaxLoops {
        repeat,
        is_round,
        is_even,
    })
}

/// How far vertices are from their middle, and this middle.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn size(mesh: &EditMesh) -> (f32, Vec3) {
    let places = mesh.positions();
    let count = places.len() as f32;
    let middle = places.iter().sum::<Vec3>() / count;
    let distances = places.iter().map(|place| place.distance(middle));
    (distances.sum::<f32>() / count, middle)
}

#[test]
fn a_closed_line_keeps_its_size_once_relaxed() {
    for count in [3_u8, 4, 5, 6, 7, 8, 12, 32] {
        for (squash, bump) in [(1.0, 0.0), (0.5, 0.0), (0.5, 0.1), (0.0, 0.0)] {
            let points = (0..count).map(|index| {
                let angle = f32::from(index) * TAU / f32::from(count);
                let far = 1.0 + bump * f32::from(index % 3);
                Vec3::new(angle.cos() * far + 3.0, 0.0, angle.sin() * far * squash)
            });
            let ring = line(&points.collect::<Vec<_>>(), true);
            let (far, middle) = size(&ring);
            for relax in ways_to_relax() {
                let relaxed = relax.apply(&ring).unwrap();
                let (new, center) = size(&relaxed);
                assert!(
                    (new - far).abs() < 0.01 * far,
                    "{count} {squash} {bump} {relax:?}: {far} to {new}"
                );
                assert_near(center, middle);
                let places = relaxed.positions().iter();
                let most = places.map(|place| place.distance(middle));
                let most = most.fold(0.0, f32::max);
                assert!(
                    most < 2.1 * far,
                    "{count} {squash} {bump} {relax:?}: {far} to {most}"
                );
            }
        }
    }
}

#[test]
fn a_straight_line_stays_as_it_is_once_relaxed() {
    let points = [0.0, 1.0, 1.2, 4.0, 5.0].map(|along| Vec3::X * along);
    for relax in ways_to_relax().filter(|relax| !relax.is_even) {
        let relaxed = relax.apply(&line(&points, false)).unwrap();
        for (new, old) in relaxed.positions().iter().zip(points) {
            assert_near(*new, old);
        }
    }
}

#[test]
fn the_vertices_of_a_relaxed_line_stay_apart() {
    for count in [4_u8, 5, 6, 12, 32] {
        let points = (0..count).map(|index| {
            let angle = (f32::from(index) + 0.2 * f32::from(index % 2)) * TAU / f32::from(count);
            Vec3::new(angle.cos() * 2.0, 0.0, angle.sin()) * (1.0 + 0.1 * f32::from(index % 3))
        });
        let points: Vec<_> = points.collect();
        for is_closed in [false, true] {
            let old = line(&points, is_closed);
            for relax in ways_to_relax() {
                let relaxed = relax.apply(&old).unwrap();
                let shortest = |mesh| {
                    let steps = steps(mesh);
                    let shortest = steps.iter().copied().fold(f32::MAX, f32::min);
                    shortest / steps.iter().sum::<f32>()
                };
                let [new, old] = [&relaxed, &old].map(shortest);
                assert!(
                    new > 0.6 * old,
                    "{count} {is_closed} {relax:?}: {old} to {new}"
                );
            }
        }
    }
}

#[test]
fn what_is_not_a_number_is_refused() {
    let square = all(waves());
    let is_refused = |operation: &dyn Fn() -> bool| assert!(operation());
    let strength = f32::NAN;
    is_refused(&|| {
        let circle = ToCircle {
            strength,
            ..ToCircle::default()
        };
        circle.apply(&square).is_err()
    });
    is_refused(&|| {
        let flatten = Flatten {
            along: FlattenAlong::View,
            view: Mat3::ZERO,
            ..Flatten::default()
        };
        flatten.apply(&square).is_err()
    });
    is_refused(&|| {
        let grid = SnapToGrid {
            step: strength,
            ..SnapToGrid::default()
        };
        grid.apply(&square).is_err()
    });
    is_refused(&|| {
        let point = SnapTo {
            point: Vec3::NAN,
            ..SnapTo::default()
        };
        point.apply(&square).is_err()
    });
    is_refused(&|| {
        let warp = Warp {
            angle: strength,
            ..Warp::default()
        };
        warp.apply(&square).is_err()
    });
}

#[test]
fn a_selection_goes_to_a_point_or_to_the_active_element() {
    let half = select(cube(), Domain::Vertex, |vertex| vertex < 4);
    let to = |to, keeps_shape| SnapTo {
        to,
        point: Vec3::new(1.0, 2.0, 3.0),
        keeps_shape,
        ..SnapTo::default()
    };
    let gathered = to(SnapPoint::Point, false).apply(&half).unwrap();
    assert!((0..4).all(|vertex| gathered.position(vertex) == Vec3::new(1.0, 2.0, 3.0)));
    assert_eq!(gathered.position(5), cube().position(5));
    let moved = to(SnapPoint::Point, true).apply(&half).unwrap();
    let sum: Vec3 = (0..4).map(|vertex| moved.position(vertex)).sum();
    assert_near(sum / 4.0, Vec3::new(1.0, 2.0, 3.0));
    assert!(to(SnapPoint::Active, false).apply(&half).is_err());
    let mut picked = half;
    pick(&mut picked, Domain::Vertex, &[2]);
    let active = to(SnapPoint::Active, false).apply(&picked).unwrap();
    assert_eq!(active.position(0), cube().position(2));
    let of_edges = SnapTo {
        what: Elements::Edges,
        ..to(SnapPoint::Active, false)
    };
    assert!(of_edges.apply(&picked).is_err());
    let merged = Merge {
        place: MergeAt::Point,
        point: Vec3::ONE * 2.0,
    };
    let merged = merged.apply(&picked).unwrap();
    assert!(merged.positions().contains(&(Vec3::ONE * 2.0)));
}

#[test]
fn a_selection_goes_on_the_grid_of_the_world() {
    let place = Affine3A::from_scale_rotation_translation(
        Vec3::new(1.3, 0.7, 2.0),
        Quat::from_rotation_y(0.4),
        Vec3::new(0.3, 0.2, 0.1),
    );
    let grid = SnapToGrid {
        step: 0.5,
        object: ObjectSpace::new(&place),
    };
    let snapped = grid.apply(&all(cube())).unwrap();
    for (new, old) in snapped.positions().iter().zip(cube().positions()) {
        let [new, old] = [new, old].map(|it| place.transform_point3(*it));
        assert_near((new * 2.0).round(), new * 2.0);
        assert!((new - old).abs().max_element() <= 0.2501);
    }
    let flat = SnapToGrid {
        object: ObjectSpace::new(&Affine3A::from_scale(Vec3::new(1.0, 0.0, 1.0))),
        ..SnapToGrid::default()
    };
    assert!(flat.apply(&all(cube())).is_err());
}

#[test]
fn a_selection_bends_around_a_point() {
    let points = (0_u8..5).map(|index| Vec3::new(f32::from(index), 2.0, 0.5));
    let bar = line(&points.collect::<Vec<_>>(), false);
    let warp = Warp {
        angle: PI,
        ..Warp::default()
    };
    let bent = warp.apply(&bar).unwrap();
    assert_near(bent.position(0), Vec3::new(-2.0, 0.0, 0.5));
    assert_near(bent.position(2), Vec3::new(0.0, 2.0, 0.5));
    assert_near(bent.position(4), Vec3::new(2.0, 0.0, 0.5));
    let above = Warp {
        view: Mat3::from_cols(Vec3::X, Vec3::NEG_Z, Vec3::Y),
        ..warp
    };
    let points = [Vec3::new(-1.0, 0.0, -1.0), Vec3::new(1.0, 0.0, -1.0)];
    let bent = above.apply(&line(&points, false)).unwrap();
    assert_near(bent.position(0), Vec3::NEG_X);
    assert_near(bent.position(1), Vec3::X);
    let upright = line(&[Vec3::ZERO, Vec3::Y], false);
    assert!(Warp::default().apply(&upright).is_err());
}

#[test]
fn a_line_of_edges_goes_on_the_closest_drawn_line() {
    let points = (0_u8..5).map(|index| Vec3::new(f32::from(index * index) / 4.0, 0.0, 0.0));
    let points: Vec<_> = points.collect();
    let edges = line(&points, false);
    let drawn = |points: &[Vec3]| DrawnLine {
        points: points.to_vec(),
    };
    let near = [Vec3::new(4.0, 1.0, 0.0), Vec3::new(0.0, 1.0, 0.0)];
    let far = near.map(|point| point * 5.0);
    let follow = |spread, strength| FollowLines {
        lines: vec![drawn(&[]), drawn(&far), drawn(&near)],
        spread,
        strength,
    };
    let up = |x: f32| Vec3::new(x, 1.0, 0.0);
    for spread in [LineSpread::AsBefore, LineSpread::Closest] {
        let there = follow(spread, 1.0).apply(&edges).unwrap();
        for (vertex, point) in (0..).zip(&points) {
            assert_near(there.position(vertex), up(point.x));
        }
    }
    let there = follow(LineSpread::Even, 1.0).apply(&edges).unwrap();
    assert_near(there.position(1), up(1.0));
    let halfway = follow(LineSpread::Even, 0.5).apply(&edges).unwrap();
    assert_near(halfway.position(1), Vec3::new(0.625, 0.5, 0.0));
    assert!(FollowLines::default().apply(&edges).is_err());
    let vertices = select(grid(3), Domain::Vertex, |vertex| vertex == 5);
    assert!(follow(LineSpread::Even, 1.0).apply(&vertices).is_err());
}

#[test]
fn a_ring_does_not_turn_when_it_follows_a_line() {
    let ring = |count: u16, far: f32, start: f32, way: f32| -> Vec<Vec3> {
        let points = (0..count).map(|index| {
            let angle = start + way * f32::from(index) * TAU / f32::from(count);
            Vec3::new(angle.cos() * far, 0.0, angle.sin() * far)
        });
        points.collect()
    };
    let edges = line(&ring(8, 1.0, 0.0, 1.0), true);
    for (start, way) in [(0.0, 1.0), (2.0, 1.0), (4.0, -1.0)] {
        let points = ring(256, 2.0, start, way);
        let follow = FollowLines {
            lines: vec![DrawnLine { points }],
            ..FollowLines::default()
        };
        let there = follow.apply(&edges).unwrap();
        for vertex in 0..8 {
            let wanted = edges.position(vertex) * 2.0;
            let place = there.position(vertex);
            assert!(place.distance(wanted) < 2e-2, "{place} is not {wanted}");
        }
    }
}

/// It turns half as much as the selected one, at the same distance from the axis.
#[test]
fn what_follows_a_rotation_goes_around_the_axis_too() {
    let points = mesh(&[[1.0, 0.0, 0.0], [1.0, 1.0, 0.0]], &[], &[]);
    let rotate = Rotate {
        angle: PI,
        spread: Spread {
            radius: 2.0,
            fade: Fade::Linear,
            ..Spread::default()
        },
        ..Rotate::default()
    };
    let first = select(points, Domain::Vertex, |vertex| vertex == 0);
    let turned = rotate.apply(&first).unwrap();
    assert_near(turned.position(0), Vec3::NEG_X);
    assert_near(turned.position(1), Vec3::new(0.0, 1.0, -1.0));
}
