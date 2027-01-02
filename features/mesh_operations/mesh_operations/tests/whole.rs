//! Operations on whole meshes: mirrors, shapes around others, order and values.

use edit_mesh_types::{Domain, EditMesh, Relief, Weight, Weights, names};
use glam::{Mat3, Vec3};
use mesh_operations::*;
use mesh_testing::{
    all, assert_ball, assert_closed, ball, counts, cube, grid, mesh, select, sides, volume,
};
use mesh_tools_types::Selection;
use modeling_types::Operation;
use std::f32::consts::FRAC_PI_4;

/// The mesh, moved.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `offset` - How far.
fn moved(mut mesh: EditMesh, offset: Vec3) -> EditMesh {
    mesh.positions_mut()
        .iter_mut()
        .for_each(|place| *place += offset);
    mesh
}

/// Checks that the reflection of each vertex along X is a vertex.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn assert_symmetric(mesh: &EditMesh) {
    let places = mesh.positions();
    for place in places {
        let other = *place * Vec3::new(-1.0, 1.0, 1.0);
        assert!(places.iter().any(|it| it.distance(other) < 1e-5), "{place}");
    }
}

/// The cube goes from -0.5 to 1.5 or the other way, so the side that stays is thin or large.
#[test]
fn a_side_replaces_the_other_one() {
    let off_center = all(moved(cube(), Vec3::X * 0.5));
    for (keeps, expected) in [(Half::Below, 4.0), (Half::Above, 12.0)] {
        let half = Symmetrize {
            keeps,
            ..Symmetrize::default()
        };
        let whole = half.apply(&off_center).unwrap();
        assert_closed(&whole);
        assert_symmetric(&whole);
        assert!(
            (volume(&whole) - expected).abs() < 1e-4,
            "{}",
            volume(&whole)
        );
        assert_eq!(counts(&whole), [12, 20, 10]);
        assert_eq!(Selection::of(&whole).elements(Domain::Face).count(), 10);
    }
}

#[test]
fn every_axis_can_be_a_mirror() {
    let turned = Mat3::from_axis_angle(Vec3::new(1.0, 2.0, 3.0).normalize(), 0.7);
    for axis in [Axis::X, Axis::Y, Axis::Z] {
        let mut mesh = all(ball(9));
        mesh.positions_mut()
            .iter_mut()
            .for_each(|place| *place = turned * *place);
        let symmetry = Symmetrize {
            axis,
            ..Symmetrize::default()
        };
        let whole = symmetry.apply(&mesh).unwrap();
        assert_closed(&whole);
        assert_ball(&whole);
    }
}

/// The middle vertices of the grid are almost on the mirror, so nothing is cut.
#[test]
fn what_is_on_the_mirror_stays() {
    let middle = moved(grid(2), Vec3::X * 0.00005 - Vec3::X * grid(2).position(4).x);
    let whole = Symmetrize::default().apply(&all(middle)).unwrap();
    assert_eq!(counts(&whole), [9, 12, 4]);
    assert_symmetric(&whole);
}

#[test]
fn only_the_selection_becomes_symmetric() {
    let two = cube().joined(
        &cube(),
        glam::Affine3A::from_translation(Vec3::new(1.0, 5.0, 0.0)),
    );
    let first = select(two.clone(), Domain::Vertex, |vertex| vertex < 8);
    let whole = Symmetrize::default().apply(&first).unwrap();
    assert!((volume(&whole) - 16.0).abs() < 1e-4);
    assert!(
        two.positions()[8..]
            .iter()
            .all(|it| whole.positions().contains(it))
    );
    let away = select(moved(cube(), Vec3::X * 9.0), Domain::Vertex, |_| true);
    assert!(Symmetrize::default().apply(&away).is_err());
}

#[test]
fn an_edge_without_a_face_is_cut_at_the_mirror() {
    let line = mesh(&[[-1.0, 0.0, 0.0], [3.0, 4.0, 0.0]], &[], &[[0, 1]]);
    let whole = Symmetrize::default().apply(&all(line)).unwrap();
    assert_eq!(counts(&whole), [3, 2, 0]);
    assert_symmetric(&whole);
}

#[test]
fn the_other_side_has_the_other_groups() {
    let mut half = all(cube());
    let weight = vec![Weight {
        group: 0,
        value: 1.0,
    }];
    let weights = Weights::new(vec!["Hand.L".to_owned()], vec![weight; 8]).unwrap();
    half.set_weights(weights).unwrap();
    let whole = Symmetrize::default().apply(&half).unwrap();
    let groups = whole.weights().groups();
    assert_eq!(groups, ["Hand.L", "Hand.R"]);
    for (vertex, place) in (0..).zip(whole.positions()) {
        let of = |group| {
            let mut weights = whole.weights().of(vertex).iter();
            weights
                .find(|it| it.group == group)
                .map_or(0.0, |it| it.value)
        };
        let expected = if place.x < 0.0 {
            [1.0, 0.0]
        } else {
            [0.0, 1.0]
        };
        let expected = if place.x == 0.0 { [0.5, 0.5] } else { expected };
        assert_eq!([of(0), of(1)], expected);
    }
}

#[test]
fn vertices_find_their_reflection() {
    let points = [
        [-1.0, 0.0, 0.0],
        [1.02, 0.0, 0.0],
        [0.01, 3.0, 0.0],
        [5.0, 0.0, 0.0],
    ];
    let points = all(mesh(&points, &[], &[]));
    let snapped = |follows| {
        let snap = SnapToSymmetry {
            follows,
            ..SnapToSymmetry::default()
        };
        snap.apply(&points).unwrap()
    };
    let x = |mesh: &EditMesh| mesh.positions().iter().map(|it| it.x).collect::<Vec<_>>();
    let middle = snapped(Meeting::Middle);
    assert_eq!(x(&middle)[..2], [-1.01, 1.01]);
    assert_eq!(x(&middle)[2..], [0.0, 5.0]);
    assert_eq!(x(&snapped(Meeting::Below)), [-1.0, 1.0, 0.0, 5.0]);
    assert_eq!(x(&snapped(Meeting::Above)), [-1.02, 1.02, 0.0, 5.0]);
    let alone: Vec<_> = Selection::of(&middle).elements(Domain::Vertex).collect();
    assert_eq!(alone, [3]);
}

#[test]
fn a_reflection_still_looks_outside() {
    let shape = all(moved(cube(), Vec3::X * 3.0));
    let mirrored = MirrorSelected::default().apply(&shape).unwrap();
    assert!((volume(&mirrored) - 8.0).abs() < 1e-4);
    let around = |mesh: &EditMesh| Selection::of(mesh).center(mesh).x;
    assert!((around(&mirrored) - 3.0).abs() < 1e-5);
    let origin = MirrorSelected {
        place: MirrorPlace::Origin,
        ..MirrorSelected::default()
    };
    let mirrored = origin.apply(&shape).unwrap();
    assert!((around(&mirrored) + 3.0).abs() < 1e-5);
    assert!((volume(&mirrored) - 8.0).abs() < 1e-4);
}

#[test]
fn a_hull_goes_around_the_selection() {
    let two = cube().joined(&cube(), glam::Affine3A::from_translation(Vec3::X * 4.0));
    let hull = ConvexHull::default().apply(&all(two.clone())).unwrap();
    assert_closed(&hull);
    assert_eq!(counts(&hull), [8, 12, 6]);
    assert_eq!(sides(&hull), [4; 6]);
    assert!((volume(&hull) - 24.0).abs() < 1e-3);
    let first = select(two, Domain::Vertex, |vertex| vertex < 8);
    let hull = ConvexHull::default().apply(&first).unwrap();
    assert_eq!(counts(&hull), [16, 24, 12]);
    assert_closed(&hull);
}

#[test]
fn a_hull_can_leave_what_is_inside() {
    let small = glam::Affine3A::from_scale(Vec3::splat(0.5));
    let nested = all(cube().joined(&cube(), small));
    let hull = ConvexHull::default().apply(&nested).unwrap();
    assert_eq!(counts(&hull), [8, 12, 6]);
    let around = ConvexHull {
        removes_inside: false,
        joins_flat: false,
    };
    let hull = around.apply(&nested).unwrap();
    assert_eq!(counts(&hull), [16, 30, 18]);
    assert_closed(&hull);
}

/// A hull of points keeps the values of the faces that were there.
#[test]
fn a_hull_of_points_works_too() {
    let points = select(cube(), Domain::Vertex, |_| true);
    let mut points = Delete {
        what: Removed::EdgesAndFaces,
    }
    .apply(&points)
    .unwrap();
    points = all(points);
    let hull = ConvexHull::default().apply(&points).unwrap();
    assert_closed(&hull);
    let mut marked = all(cube());
    marked
        .values_mut::<bool>(Domain::Face, names::SMOOTH)
        .fill(true);
    let hull = ConvexHull::default().apply(&marked).unwrap();
    let smooth = hull.values::<bool>(Domain::Face, names::SMOOTH).unwrap();
    assert_eq!(smooth, [true; 6]);
    let flat = ConvexHull::default().apply(&all(grid(3))).unwrap();
    assert_eq!(counts(&flat), [4, 4, 1]);
    let line = mesh(&[[0.0; 3], [1.0; 3], [2.0; 3]], &[], &[]);
    assert!(ConvexHull::default().apply(&all(line)).is_err());
}

#[test]
fn elements_get_another_order() {
    let points = all(grid(2));
    let sorted = |by, what| {
        let sort = Sort {
            what,
            by,
            ..Sort::default()
        };
        let sorted = sort.apply(&points).unwrap();
        assert_eq!(counts(&sorted), counts(&points));
        assert!((area(&sorted) - area(&points)).abs() < 1e-5);
        sorted
    };
    let reversed = sorted(Order::Reversed, Elements::Vertices);
    assert_eq!(reversed.position(0), points.position(8));
    assert_eq!(reversed.position(8), points.position(0));
    let left = sorted(Order::Sideways, Elements::Vertices);
    assert!(left.positions().windows(2).all(|it| it[0].x <= it[1].x));
    let near = sorted(Order::Distance, Elements::Vertices);
    let away = |it: &Vec3| it.length();
    assert!(near.positions().is_sorted_by_key(away));
    let closest = sorted(Order::Depth, Elements::Vertices);
    assert!(closest.positions().windows(2).all(|it| it[0].z >= it[1].z));
    let faces = sorted(Order::Reversed, Elements::Faces);
    let corner = |mesh: &EditMesh, face| mesh.position(mesh.face(face).vertices().next().unwrap());
    assert_eq!(corner(&faces, 0), corner(&points, 3));
    let edges = sorted(Order::Reversed, Elements::Edges);
    assert_eq!(edges.edges()[0], points.edges()[11]);
    let random = sorted(Order::Random, Elements::Vertices);
    assert_ne!(random.positions(), points.positions());
}

/// How large the faces of a mesh are.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn area(mesh: &EditMesh) -> f32 {
    let faces = 0..mesh.count(Domain::Face) as u32;
    faces.map(|face| mesh.face_area_normal(face).length()).sum()
}

#[test]
fn only_selected_elements_change_places() {
    let some = select(grid(2), Domain::Vertex, |vertex| [2, 5].contains(&vertex));
    let sort = |by| Sort {
        by,
        ..Sort::default()
    };
    let reversed = sort(Order::Reversed).apply(&some).unwrap();
    assert_eq!(reversed.position(2), some.position(5));
    assert_eq!(reversed.position(3), some.position(3));
    let first = sort(Order::Selected).apply(&some).unwrap();
    assert_eq!(first.position(0), some.position(2));
    assert_eq!(first.position(1), some.position(5));
    assert_eq!(first.position(2), some.position(0));
    let chosen: Vec<_> = Selection::of(&first).elements(Domain::Vertex).collect();
    assert_eq!(chosen, [0, 1]);
    assert!(sort(Order::Material).apply(&some).is_err());
}

#[test]
fn elements_get_values() {
    let some = select(cube(), Domain::Vertex, |vertex| vertex < 2);
    let set = |name: &str, value| SetAttribute {
        name: name.to_owned(),
        value,
        ..SetAttribute::default()
    };
    let one = set("wind", Given::Number(0.5)).apply(&some).unwrap();
    let values = one.values::<f32>(Domain::Vertex, "wind").unwrap();
    assert_eq!(values[..3], [0.5, 0.5, 0.0]);
    assert!(set("wind", Given::Mark(true)).apply(&one).is_err());
    assert!(set("wind", Given::Number(f32::NAN)).apply(&one).is_err());
    assert!(
        set(names::SELECTED, Given::Mark(false))
            .apply(&one)
            .is_err()
    );
    assert!(set(" ", Given::Whole(1)).apply(&one).is_err());
    let edges = SetAttribute {
        what: Elements::Edges,
        ..set("way", Given::Vector(Vec3::Y))
    };
    let edges = edges.apply(&one).unwrap();
    let ways = edges.values::<Vec3>(Domain::Edge, "way").unwrap();
    assert_eq!(ways.iter().filter(|it| **it == Vec3::Y).count(), 1);
    let faces = SetAttribute {
        what: Elements::Faces,
        ..SetAttribute::default()
    };
    assert!(faces.apply(&some).is_err());
}

#[test]
fn new_shapes_are_closed() {
    for cuts in 0..4 {
        let ball = AddIcosphere {
            radius: 1.0,
            cuts,
            ..AddIcosphere::default()
        };
        let ball = ball.apply(&EditMesh::default()).unwrap();
        assert_closed(&ball);
        assert_eq!(ball.count(Domain::Face), 20 << (2 * cuts));
        assert!(
            ball.positions()
                .iter()
                .all(|it| (it.length() - 1.0).abs() < 1e-5)
        );
        assert!(volume(&ball) > 2.5);
    }
    for (turns, loops) in [(2, 3), (3, 2), (1, 0), (5, 7)] {
        let knot = AddKnot {
            turns,
            loops,
            ..AddKnot::default()
        };
        let knot = knot.apply(&EditMesh::default()).unwrap();
        assert_closed(&knot);
        assert!(volume(&knot) > 0.0, "{}", volume(&knot));
        let uv = knot
            .values::<glam::Vec2>(Domain::Corner, names::UV)
            .unwrap();
        assert!(
            uv.iter()
                .all(|it| it.min_element() >= 0.0 && it.max_element() <= 1.0)
        );
    }
}

/// The faces that were there but are not selected are replaced, not doubled.
#[test]
fn a_hull_has_no_face_twice() {
    for left in 0..6 {
        let some = select(cube(), Domain::Face, |face| face != left);
        let hull = ConvexHull::default().apply(&some).unwrap();
        assert_closed(&hull);
        assert_eq!(counts(&hull), [8, 12, 6]);
    }
}

#[test]
fn an_almost_flat_hull_is_a_single_face() {
    let turn = Mat3::from_rotation_x(0.7) * Mat3::from_rotation_z(0.4);
    let mut thin = grid(3);
    let places = thin.positions_mut().iter_mut().enumerate();
    places.for_each(|(index, place)| {
        place.y = (index % 3) as f32 * 1e-6;
        *place = turn * *place;
    });
    let hull = ConvexHull::default().apply(&all(thin)).unwrap();
    assert_eq!(hull.count(Domain::Face), 1);
}

#[test]
fn known_values_have_a_single_kind() {
    let cube = all(cube());
    let set = |name: &str, value| {
        let set = SetAttribute {
            what: Elements::Edges,
            name: name.to_owned(),
            value,
        };
        set.apply(&cube)
    };
    assert!(set(names::SHARP, Given::Number(1.0)).is_err());
    assert!(set(names::CREASE, Given::Mark(true)).is_err());
    assert!(set(names::MATERIAL, Given::Number(1.0)).is_err());
    assert!(set(" .hidden", Given::Mark(true)).is_err());
    assert!(set(names::SHARP, Given::Mark(true)).is_ok());
    assert!(set(names::CREASE, Given::Number(0.5)).is_ok());
}

#[test]
fn vertices_at_the_same_place_are_snapped_together() {
    let mut half = moved(grid(1), Vec3::X * -0.5);
    for place in half.positions_mut().iter_mut().filter(|it| it.x < 0.0) {
        place.x -= 0.02;
    }
    let two = all(half.joined(&half, glam::Affine3A::IDENTITY));
    let snapped = SnapToSymmetry::default().apply(&two).unwrap();
    let (first, second) = snapped.positions().split_at(4);
    assert_eq!(first, second);
    assert_symmetric(&snapped);
}

#[test]
fn a_shape_with_an_endless_size_is_refused() {
    let endless = AddIcosphere {
        radius: f32::NAN,
        ..AddIcosphere::default()
    };
    assert!(endless.apply(&EditMesh::default()).is_err());
}

/// The object is ten times wider than its mesh, and seen from a corner: the first point is the closest one.
#[test]
fn what_is_near_comes_first_in_a_stretched_object() {
    let [far, near] = [[0.0, 0.0, 2.0], [1.0, 0.0, 0.0]];
    let points = all(mesh(&[far, near], &[], &[]));
    let narrow = Mat3::from_diagonal(Vec3::new(0.1, 1.0, 1.0));
    let sort = Sort {
        view: narrow * Mat3::from_rotation_y(FRAC_PI_4),
        ..Sort::default()
    };
    let sorted = sort.apply(&points).unwrap();
    assert_eq!(sorted.position(0), Vec3::from(near));
    let flat = Sort {
        view: Mat3::ZERO,
        ..Sort::default()
    };
    assert!(flat.apply(&points).is_err());
}

/// The faces around the only selected one keep its vertices.
#[test]
fn what_is_only_on_the_other_side_has_no_reflection() {
    let cube = cube();
    let is_right = |face: u32| {
        let mut vertices = cube.face(face).vertices();
        vertices.all(|vertex| cube.position(vertex).x > 0.0)
    };
    let right = select(cube.clone(), Domain::Face, is_right);
    assert_eq!(Selection::of(&right).elements(Domain::Face).count(), 1);
    let symmetric = Symmetrize::default().apply(&right);
    assert!(symmetric.is_err(), "{:?}", symmetric.map(|it| counts(&it)));
}

#[test]
fn a_side_that_only_touches_the_mirror_is_empty() {
    let beside = all(moved(cube(), Vec3::X));
    let symmetric = Symmetrize::default().apply(&beside);
    assert!(symmetric.is_err(), "{:?}", symmetric.map(|it| counts(&it)));
}

#[test]
fn details_stay_outside_of_a_part_that_is_mirrored() {
    let two = cube().joined(&cube(), glam::Affine3A::from_translation(Vec3::X * 5.0));
    let mut detailed = select(two, Domain::Vertex, |vertex| vertex < 8);
    let corners = detailed.count(Domain::Corner);
    let mut relief = Relief::flat(corners, 1);
    relief.set_offsets(1, vec![Vec3::Z * 0.1; corners * Relief::points(1)]);
    detailed.set_relief(Some(relief)).unwrap();
    let some = MirrorSelected::default().apply(&detailed).unwrap();
    let whole = MirrorSelected::default().apply(&all(detailed)).unwrap();
    for mirrored in [some, whole] {
        let offsets = mirrored.relief().unwrap().offsets(1);
        let inside = offsets.iter().filter(|it| it.z < 0.0).count();
        assert_eq!(inside, 0, "of {}", offsets.len());
    }
}

#[test]
fn a_flat_hull_looks_like_what_was_there() {
    let hull_of = |mesh| ConvexHull::default().apply(&mesh).unwrap();
    for face in 0..6 {
        let some = hull_of(select(cube(), Domain::Face, |it| it == face));
        assert_closed(&some);
        let faces: Vec<Vec<u32>> = cube().faces().map(|it| it.vertices().collect()).collect();
        let others = (0..).zip(faces).filter(|(it, _)| *it != face);
        let others: Vec<_> = others.map(|(_, face)| face).collect();
        let open = EditMesh::new(cube().positions().to_vec(), &others, &[]).unwrap();
        let corners: Vec<_> = cube().face(face).vertices().collect();
        let lid = hull_of(select(open, Domain::Vertex, |it| corners.contains(&it)));
        assert_closed(&lid);
    }
    let mut turned = all(grid(3));
    turned = Flip.apply(&turned).unwrap();
    assert!(hull_of(turned).face_normal(0).y < 0.0);
}
