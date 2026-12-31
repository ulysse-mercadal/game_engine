//! Operations on faces and on the edges between them.

use edit_mesh_types::{Domain, EditMesh, names};
use glam::{EulerRot, Mat3, Quat, Vec2, Vec3};
use mesh_operations::*;
use mesh_testing::{
    all, assert_ball, assert_closed, ball, counts, cube, edge, grid, mesh, select, sides, volume,
};
use mesh_tools_types::{CrossedLines, Selection};
use modeling_types::Operation;
use std::f32::consts::TAU;

/// The space that all the faces take.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn area(mesh: &EditMesh) -> f32 {
    let faces = 0..mesh.count(Domain::Face) as u32;
    faces
        .map(|face| mesh.face_area_normal(face).length() / 2.0)
        .sum()
}

/// The texture coordinates of each corner.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn uvs(mesh: &EditMesh) -> Vec<Vec2> {
    let corners = 0..mesh.count(Domain::Corner) as u32;
    let uvs = corners.map(|corner| mesh.value(Domain::Corner, names::UV, corner));
    uvs.collect()
}

/// The places of the vertices, in an order that does not depend on their numbers.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn places(mesh: &EditMesh) -> Vec<[i32; 3]> {
    let places = mesh.positions().iter();
    let places = places.map(|place| (*place * 1000.0).round().as_ivec3().to_array());
    let mut places: Vec<_> = places.collect();
    places.sort_unstable();
    places
}

/// Two squares next to each other, with the edge between them selected.
fn two_squares() -> EditMesh {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ];
    let mesh = mesh(&points, &[&[0, 1, 4, 5], &[1, 2, 3, 4]], &[]);
    let middle = edge(&mesh, 1, 4);
    select(mesh, Domain::Edge, |edge| edge == middle)
}

#[test]
fn faces_are_cut_from_their_center() {
    let flat = Poke::default().apply(&all(cube())).unwrap();
    assert_eq!(counts(&flat), [14, 36, 24]);
    assert_ball(&flat);
    assert!((volume(&flat) - 8.0).abs() < 1e-4);
    let height = |height, is_relative| Poke {
        height,
        is_relative,
    };
    let far = |mesh: &EditMesh| {
        mesh.positions()
            .iter()
            .fold(0.0, |far: f32, it| far.max(it.x))
    };
    let high = height(0.5, false).apply(&all(cube())).unwrap();
    assert!((far(&high) - 1.5).abs() < 1e-5);
    let relative = height(0.5, true).apply(&all(cube())).unwrap();
    assert!((far(&relative) - 2.0).abs() < 1e-5);
}

#[test]
fn an_edge_turns_and_comes_back() {
    let turn = |backwards| RotateEdge { backwards };
    let mesh = two_squares();
    let turned = turn(false).apply(&mesh).unwrap();
    assert_eq!(sides(&turned), [4, 4]);
    assert!((area(&turned) - 2.0).abs() < 1e-5);
    assert_ne!(turned.edges(), mesh.edges());
    let selected = Selection::of(&turned);
    let new = selected.elements(Domain::Edge).next().unwrap();
    assert_ne!(turned.edges()[new as usize], [1, 4]);
    let back = turn(true).apply(&turned).unwrap();
    assert!(edge(&back, 1, 4) < 7);
    let other = turn(true).apply(&mesh).unwrap();
    assert_ne!(other.edges(), turned.edges());
    let border = select(mesh, Domain::Edge, |edge| edge == 0);
    assert!(turn(false).apply(&border).is_err());
}

#[test]
fn edges_turn_without_opening_a_ball() {
    let ball = Triangulate.apply(&all(ball(8))).unwrap();
    let every_third = select(ball, Domain::Edge, |edge| edge % 3 == 0);
    let turned = RotateEdge { backwards: false };
    assert_ball(&turned.apply(&every_third).unwrap());
}

#[test]
fn triangles_become_squares_again() {
    let triangles = Triangulate.apply(&all(cube())).unwrap();
    let squares = TrianglesToQuads::default().apply(&triangles).unwrap();
    assert_eq!(counts(&squares), [8, 12, 6]);
    assert_ball(&squares);
    assert!((volume(&squares) - 8.0).abs() < 1e-4);
    let mut flat = Triangulate.apply(&all(grid(4))).unwrap();
    let squares = TrianglesToQuads::default().apply(&flat).unwrap();
    assert_eq!(sides(&squares), [4; 16]);
    flat.values_mut::<bool>(Domain::Edge, names::SEAM)
        .fill(true);
    assert!(TrianglesToQuads::default().apply(&flat).is_err());
    let crossed = CrossedLines {
        seams: true,
        ..CrossedLines::default()
    };
    let across = TrianglesToQuads {
        crossed,
        ..TrianglesToQuads::default()
    };
    assert_eq!(sides(&across.apply(&flat).unwrap()), [4; 16]);
}

#[test]
fn a_bent_face_is_drawn_along_the_other_diagonal() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.5],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.5],
    ];
    let mesh = all(mesh(&points, &[&[0, 1, 2, 3]], &[]));
    let drawn = |mesh: &EditMesh| {
        let mut triangles = mesh.face_triangles(0);
        triangles.iter_mut().for_each(|sides| sides.sort_unstable());
        triangles.sort_unstable();
        triangles
    };
    let changed = ChangeDiagonal.apply(&mesh).unwrap();
    assert_ne!(drawn(&changed), drawn(&mesh));
    let back = ChangeDiagonal.apply(&changed).unwrap();
    assert_eq!(drawn(&back), drawn(&mesh));
    let triangles = Triangulate.apply(&mesh).unwrap();
    assert!(ChangeDiagonal.apply(&triangles).is_err());
}

#[test]
fn texture_coordinates_turn_inside_of_a_face() {
    let mesh = all(grid(1));
    let turn = |backwards| RotateUvs { backwards };
    let turned = turn(false).apply(&mesh).unwrap();
    let mut expected = uvs(&mesh);
    expected.rotate_right(1);
    assert_eq!(uvs(&turned), expected);
    assert_eq!(uvs(&turn(true).apply(&turned).unwrap()), uvs(&mesh));
    let reversed = ReverseUvs.apply(&mesh).unwrap();
    assert_ne!(uvs(&reversed), uvs(&mesh));
    assert_eq!(uvs(&ReverseUvs.apply(&reversed).unwrap()), uvs(&mesh));
    assert!(ReverseUvs.apply(&all(cube())).is_err());
}

#[test]
fn vertices_of_a_face_are_connected() {
    let mesh = select(cube(), Domain::Vertex, |vertex| [0, 3].contains(&vertex));
    let cut = ConnectPairs.apply(&mesh).unwrap();
    assert_eq!(counts(&cut), [8, 13, 7]);
    assert_ball(&cut);
    let neighbors = select(cube(), Domain::Vertex, |vertex| vertex < 2);
    assert!(ConnectPairs.apply(&neighbors).is_err());
}

#[test]
fn a_line_of_edges_cuts_its_face() {
    let points = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 2.0, 0.0],
        [0.0, 2.0, 0.0],
        [1.5, 1.0, 0.0],
    ];
    let line = [[0, 4], [4, 2]];
    let whole = all(mesh(&points, &[&[0, 1, 2, 3]], &line));
    let cut = SplitByEdges.apply(&whole).unwrap();
    assert_eq!(counts(&cut), [5, 6, 2]);
    assert_eq!(sides(&cut), [4, 4]);
    assert!((area(&cut) - 4.0).abs() < 1e-5);
    let open = all(mesh(&points, &[&[0, 1, 2, 3]], &line[..1]));
    assert!(SplitByEdges.apply(&open).is_err());
}

#[test]
fn a_subdivision_is_taken_back() {
    let cuts = Subdivide::default();
    let finer = cuts.apply(&all(cube())).unwrap();
    let back = Unsubdivide::default().apply(&finer).unwrap();
    assert_eq!(counts(&back), counts(&cube()));
    assert_eq!(places(&back), places(&cube()));
    assert_ball(&back);
    let levels = |levels| Unsubdivide { levels };
    let same = levels(0).apply(&finer).unwrap();
    assert_eq!(counts(&same), counts(&finer));
    let back = levels(1).apply(&all(grid(4))).unwrap();
    assert_eq!(places(&back).len(), 9);
    assert_eq!(uvs(&back).len(), 16);
    let one = levels(5).apply(&all(grid(4))).unwrap();
    assert_eq!(counts(&one), [4, 4, 1]);
    assert!((area(&one) - 16.0).abs() < 1e-4);
}

#[test]
fn triangles_become_more_even() {
    let angle = |index: u32| index as f32 * TAU / 24.0;
    let around = (0..24).map(|index| [angle(index).cos() * 3.0, angle(index).sin(), 0.0]);
    let points: Vec<_> = around.collect();
    let fan: Vec<_> = (1..23).map(|index| [0, index, index + 1]).collect();
    let fan: Vec<_> = fan.iter().map(|face| &face[..]).collect();
    let fan = all(mesh(&points, &fan, &[]));
    let even = Beautify::default().apply(&fan).unwrap();
    assert_eq!(counts(&even), counts(&fan));
    assert!((area(&even) - area(&fan)).abs() < 1e-4);
    let total_length = |mesh: &EditMesh| {
        let ends = mesh.edges().iter();
        let lengths = ends.map(|ends| mesh.position(ends[0]).distance(mesh.position(ends[1])));
        lengths.sum::<f32>()
    };
    assert!(total_length(&even) < total_length(&fan) * 0.8);
}

#[test]
fn faces_become_a_solid() {
    let thickness = |thickness| SolidifyFaces { thickness };
    let solid = thickness(0.5).apply(&all(grid(3))).unwrap();
    assert_ball(&solid);
    assert!((volume(&solid) - 4.5).abs() < 1e-4);
    let below = solid
        .positions()
        .iter()
        .fold(0.0, |low: f32, it| low.min(it.y));
    assert!((below + 0.5).abs() < 1e-5);
    let part = select(grid(3), Domain::Face, |face| face == 4);
    let part = thickness(0.5).apply(&part).unwrap();
    assert_eq!(part.count(Domain::Face), 9 + 5);
}

#[test]
fn faces_become_bars() {
    let bars = WireframeFaces::default().apply(&all(cube())).unwrap();
    assert_closed(&bars);
    let space = volume(&bars);
    assert!(space > 0.0 && space < 0.1, "{space}");
    let with_faces = WireframeFaces {
        replaces: false,
        ..WireframeFaces::default()
    };
    let with_faces = with_faces.apply(&all(cube())).unwrap();
    assert_eq!(with_faces.count(Domain::Face), bars.count(Domain::Face) + 6);
}

#[test]
fn a_hole_is_filled_with_a_grid() {
    let is_inside = |face: u32| [1, 2].contains(&(face % 4)) && [1, 2].contains(&(face / 4));
    let whole = select(grid(4), Domain::Face, is_inside);
    let faces = Delete {
        what: Removed::Faces,
    };
    let open = faces.apply(&whole).unwrap();
    let is_corner = |place: Vec3| place.x.min(place.z) < 0.5 || place.x.max(place.z) > 3.5;
    let ring = |vertex| !is_corner(open.position(vertex));
    let open = select(open.clone(), Domain::Vertex, ring);
    let filled = GridFill::default().apply(&open).unwrap();
    assert_eq!(counts(&filled), counts(&grid(4)));
    assert_eq!(places(&filled), places(&grid(4)));
    assert!(
        filled
            .faces()
            .zip(0..)
            .all(|(_, face)| filled.face_area_normal(face).y > 0.0)
    );
    let columns = GridFill {
        columns: 1,
        ..GridFill::default()
    };
    assert_eq!(columns.apply(&open).unwrap().count(Domain::Face), 12 + 3);
}

#[test]
fn an_odd_line_has_no_grid() {
    let points = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let triangle = all(mesh(&points, &[], &[[0, 1], [1, 2], [2, 0]]));
    assert!(GridFill::default().apply(&triangle).is_err());
}

#[test]
fn an_extrusion_repeats() {
    let top = cube();
    let is_top = |face: u32| top.face_area_normal(face).y > 1.0;
    let top = select(top.clone(), Domain::Face, is_top);
    let repeat = ExtrudeRepeat {
        steps: 3,
        offset: Vec3::Y,
    };
    let tower = repeat.apply(&top).unwrap();
    assert_ball(&tower);
    assert_eq!(tower.count(Domain::Face), 6 + 12);
    assert!((volume(&tower) - 20.0).abs() < 1e-3);
}

#[test]
fn a_line_turns_around_an_axis() {
    let points = [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0]];
    let line = all(mesh(&points, &[], &[[0, 1]]));
    let turn = Spin {
        angle: TAU,
        ..Spin::default()
    };
    let tube = turn.apply(&line).unwrap();
    assert_eq!(counts(&tube), [24, 36, 12]);
    let screw = Spin {
        height: 1.0,
        ..turn.clone()
    };
    let screw = screw.apply(&line).unwrap();
    assert_eq!(counts(&screw), [26, 37, 12]);
    let end = Selection::of(&screw).elements(Domain::Vertex).last();
    assert!(
        screw
            .position(end.unwrap())
            .distance(Vec3::new(1.0, 2.0, 0.0))
            < 1e-4
    );
}

#[test]
fn a_face_turns_into_a_ring() {
    let points = [
        [2.0, 0.0, 0.0],
        [3.0, 0.0, 0.0],
        [3.0, 1.0, 0.0],
        [2.0, 1.0, 0.0],
    ];
    let square = all(mesh(&points, &[&[0, 1, 2, 3]], &[]));
    let turn = Spin {
        angle: TAU,
        ..Spin::default()
    };
    let ring = turn.apply(&square).unwrap();
    assert_closed(&ring);
    assert_eq!(counts(&ring), [48, 96, 48]);
}

/// After a full turn, no copy is over the first one.
#[test]
fn a_face_is_copied_around_an_axis() {
    let points = [[2.0, 0.0, 0.0], [3.0, 0.0, 0.0], [3.0, 1.0, 0.0]];
    let mesh = all(mesh(&points, &[&[0, 1, 2]], &[]));
    for (angle, copies) in [(TAU, 3), (TAU / 4.0, 4)] {
        let turn = Spin {
            steps: 4,
            copies: true,
            angle,
            ..Spin::default()
        };
        let turned = turn.apply(&mesh).unwrap();
        assert_eq!(counts(&turned), [3, 3, 1].map(|count| count * (copies + 1)));
        let selection = Selection::of(&turned);
        let last: Vec<_> = selection.elements(Domain::Face).collect();
        assert_eq!(last, [copies as u32]);
        let corner = turned.position(copies as u32 * 3);
        assert!(
            corner
                .distance(Vec3::new(0.0, 0.0, 2.0))
                .min(corner.distance(Vec3::new(0.0, 0.0, -2.0)))
                < 1e-4
        );
    }
}

/// The object makes the mesh three times wider. What turns in it stays round in the world.
#[test]
fn a_spin_is_round_in_a_stretched_object() {
    let line = all(mesh(&[[1.0, 0.0, 0.0], [1.0, 1.0, 0.0]], &[], &[[0, 1]]));
    let stretch = Mat3::from_diagonal(Vec3::new(3.0, 1.0, 1.0));
    let spin = Spin {
        angle: TAU,
        stretch: Some(stretch),
        ..Spin::default()
    };
    let tube = spin.apply(&line).unwrap();
    for place in tube.positions() {
        let seen = stretch * *place;
        assert!(
            (Vec2::new(seen.x, seen.z).length() - 3.0).abs() < 1e-4,
            "{seen}"
        );
    }
}

#[test]
fn a_smoothed_ball_keeps_its_size() {
    let ball = all(ball(12));
    let smooth = SmoothInPlace {
        factor: 1.0,
        repeat: 20,
        ..SmoothInPlace::default()
    };
    let shrinks = SmoothVertices {
        factor: 1.0,
        repeat: 20,
        ..SmoothVertices::default()
    };
    let kept = volume(&smooth.apply(&ball).unwrap());
    let shrunk = volume(&shrinks.apply(&ball).unwrap());
    let before = volume(&ball);
    assert!((kept - before).abs() < before * 0.05, "{before} {kept}");
    assert!(shrunk < before * 0.85, "{before} {shrunk}");
}

#[test]
fn sharp_edges_are_found_by_angle() {
    let marks = |mesh: &EditMesh| {
        let edges = 0..mesh.count(Domain::Edge) as u32;
        let marked = edges.filter(|edge| mesh.value(Domain::Edge, names::SHARP, *edge));
        marked.count()
    };
    let by_angle = MarkSharpByAngle::default();
    assert_eq!(marks(&by_angle.apply(&all(cube())).unwrap()), 12);
    let marked = MarkSharp { is_sharp: true }.apply(&all(ball(12))).unwrap();
    assert_eq!(marks(&by_angle.apply(&marked).unwrap()), 0);
    let keeps = MarkSharpByAngle {
        keeps_marks: true,
        ..by_angle
    };
    assert_eq!(marks(&keeps.apply(&marked).unwrap()), marks(&marked));
}

#[test]
fn a_ring_is_cut_and_stays_round() {
    let ball = ball(6);
    let is_between = |edge: u32| {
        let heights = ball.edges()[edge as usize].map(|end| ball.position(end).y);
        heights[0].min(heights[1]).abs() < 0.01 && heights[0].max(heights[1]) > 0.1
    };
    let ring = select(ball.clone(), Domain::Edge, is_between);
    let cut = |roundness| SubdivideRing { cuts: 1, roundness };
    let nearest = |mesh: &EditMesh| {
        let lengths = mesh.positions().iter().map(|place| place.length());
        lengths.fold(f32::MAX, f32::min)
    };
    let straight = cut(0.0).apply(&ring).unwrap();
    let round = cut(1.0).apply(&ring).unwrap();
    assert_ball(&round);
    assert_eq!(counts(&round)[0], counts(&ball)[0] + 12);
    assert!(nearest(&straight) < 0.97);
    assert!(nearest(&round) > 0.99, "{}", nearest(&round));
    let every_face = cut(0.0).apply(&all(grid(3))).unwrap();
    assert_eq!(every_face.count(Domain::Face), 18);
}

#[test]
fn edges_that_turn_together_do_not_become_the_same() {
    for backwards in [false, true] {
        for mesh in [cube(), Triangulate.apply(&all(cube())).unwrap()] {
            let turned = RotateEdge { backwards }.apply(&all(mesh)).unwrap();
            assert_ball(&turned);
        }
    }
}

#[test]
fn an_edge_does_not_turn_where_this_closes_a_face() {
    let points: Vec<_> = (0..8).map(|index| [index as f32, 0.0, 0.0]).collect();
    let joined = mesh(&points, &[&[0, 1, 2, 3, 4], &[2, 1, 0, 5, 6, 7]], &[]);
    let shared = edge(&joined, 0, 1);
    let joined = select(joined, Domain::Edge, |edge| edge == shared);
    let back_to_back = all(mesh(&points[..3], &[&[0, 1, 2], &[2, 1, 0]], &[]));
    for backwards in [false, true] {
        assert!(RotateEdge { backwards }.apply(&joined).is_err());
        assert!(RotateEdge { backwards }.apply(&back_to_back).is_err());
    }
}

#[test]
fn an_edge_keeps_its_marks_when_it_turns() {
    let mut mesh = two_squares();
    let middle = edge(&mesh, 1, 4);
    mesh.values_mut::<bool>(Domain::Edge, names::SEAM)[middle as usize] = true;
    let turned = RotateEdge::default().apply(&mesh).unwrap();
    let new = Selection::of(&turned).elements(Domain::Edge).next();
    assert!(turned.value::<bool>(Domain::Edge, names::SEAM, new.unwrap()));
}

#[test]
fn a_subdivision_is_taken_back_only_where_it_is_selected() {
    let one = select(grid(6), Domain::Face, |face| face == 14);
    assert!(Unsubdivide::default().apply(&one).is_err());
    let block = |face: u32| face % 6 < 2 && face / 6 < 2;
    let part = select(grid(6), Domain::Face, block);
    let part = Unsubdivide::default().apply(&part).unwrap();
    assert_eq!(part.count(Domain::Face), 33);
    assert!((area(&part) - 36.0).abs() < 1e-3);
    let mut seams = Subdivide::default().apply(&all(cube())).unwrap();
    seams
        .values_mut::<bool>(Domain::Edge, names::SEAM)
        .fill(true);
    let back = Unsubdivide::default().apply(&seams).unwrap();
    let marks: &[bool] = back.values(Domain::Edge, names::SEAM).unwrap();
    assert_eq!(marks, [true; 12]);
}

#[test]
fn a_line_only_cuts_the_face_around_it() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.5, 0.5, 0.0],
    ];
    let squares: [&[u32]; 2] = [&[0, 1, 4, 5], &[1, 2, 3, 4]];
    let right = all(mesh(&points, &squares, &[[1, 6], [6, 4]]));
    let cut = SplitByEdges.apply(&right).unwrap();
    assert_eq!(sides(&cut), [3, 4, 5]);
    assert!((area(&cut) - 2.0).abs() < 1e-5);
}

#[test]
fn lines_that_meet_cut_a_face_in_several_parts() {
    let points = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 2.0, 0.0],
        [0.0, 2.0, 0.0],
        [0.5, 1.0, 0.0],
        [9.0, 0.0, 0.0],
    ];
    let lines = [[0, 4], [1, 4], [2, 4], [3, 4], [4, 5]];
    let mut whole = mesh(&points, &[&[0, 1, 2, 3]], &lines);
    let places = whole
        .faces()
        .flat_map(|face| face.vertices().collect::<Vec<_>>());
    let places: Vec<_> = places
        .map(|vertex| whole.position(vertex).truncate())
        .collect();
    whole
        .values_mut(Domain::Corner, names::UV)
        .copy_from_slice(&places);
    let cut = SplitByEdges.apply(&all(whole)).unwrap();
    assert_eq!(sides(&cut), [3; 4]);
    assert!((area(&cut) - 4.0).abs() < 1e-5);
    for (corner, uv) in (0..).zip(uvs(&cut)) {
        let place = cut.position(cut.corner_vertex(corner)).truncate();
        assert!(uv.distance(place) < 1e-5, "{uv} {place}");
    }
}

#[test]
fn connections_stay_inside_of_visible_faces() {
    let points = [
        [0.0, 0.0, 0.0],
        [3.0, 0.0, 0.0],
        [3.0, 3.0, 0.0],
        [2.0, 3.0, 0.0],
        [2.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, 3.0, 0.0],
        [0.0, 3.0, 0.0],
    ];
    let whole = mesh(&points, &[&[0, 1, 2, 3, 4, 5, 6, 7]], &[]);
    let tips = select(whole.clone(), Domain::Vertex, |vertex| {
        [3, 6].contains(&vertex)
    });
    assert!(ConnectPairs.apply(&tips).is_err());
    let inside = select(whole, Domain::Vertex, |vertex| [0, 5].contains(&vertex));
    let cut = ConnectPairs.apply(&inside).unwrap();
    assert_eq!(cut.count(Domain::Face), 2);
    assert!((area(&cut) - 7.0).abs() < 1e-5);
    let mut hidden = select(grid(2), Domain::Vertex, |vertex| [1, 3].contains(&vertex));
    hidden.values_mut::<bool>(Domain::Face, names::HIDDEN)[0] = true;
    assert!(ConnectPairs.apply(&hidden).is_err());
}

#[test]
fn a_part_of_a_surface_gets_straight_walls() {
    let whole = cube();
    let is_top = |face: u32| whole.face_area_normal(face).y > 1.0;
    let top = select(whole.clone(), Domain::Face, is_top);
    let solid = SolidifyFaces { thickness: 0.2 }.apply(&top).unwrap();
    let inner = solid
        .positions()
        .iter()
        .filter(|place| (place.y - 0.8).abs() < 1e-5);
    assert!(
        inner
            .clone()
            .all(|place| place.x.abs() == 1.0 && place.z.abs() == 1.0)
    );
    assert_eq!(inner.count(), 4);
    let middle = select(grid(3), Domain::Face, |face| face == 4);
    let raised = SolidifyFaces { thickness: -0.5 }.apply(&middle).unwrap();
    assert_eq!(&raised.positions()[..16], grid(3).positions());
    assert!(raised.positions()[16..].iter().all(|place| place.y == 0.5));
}

#[test]
fn a_line_that_is_filled_gets_no_grid() {
    let one = select(grid(1), Domain::Edge, |_| true);
    assert!(GridFill::default().apply(&one).is_err());
    assert!(GridFill::default().apply(&all(grid(4))).is_err());
}

#[test]
fn a_large_full_turn_is_closed() {
    let points = [[100.0, 0.0, 0.0], [100.0, 1.0, 0.0]];
    let line = all(mesh(&points, &[], &[[0, 1]]));
    let turn = Spin {
        angle: TAU,
        steps: 1000,
        ..Spin::default()
    };
    assert_eq!(counts(&turn.apply(&line).unwrap()), [2000, 3000, 1000]);
}

#[test]
fn a_line_on_the_axis_stays_one_line() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
    ];
    let square = all(mesh(&points, &[&[0, 1, 2, 3]], &[]));
    let turn = |angle| Spin {
        angle,
        ..Spin::default()
    };
    let cylinder = turn(TAU).apply(&square).unwrap();
    assert_ball(&cylinder);
    assert_eq!(counts(&cylinder), [26, 60, 36]);
    let part = turn(1.0).apply(&square).unwrap();
    assert_ball(&part);
    assert_eq!(part.count(Domain::Vertex), 2 + 26);
}

#[test]
fn a_chosen_diagonal_stays_when_the_face_changes() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.5],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.5],
    ];
    let changed = ChangeDiagonal.apply(&all(mesh(&points, &[&[0, 1, 2, 3]], &[])));
    let changed = changed.unwrap();
    let cut = |mesh: &EditMesh| {
        let triangles = Triangulate.apply(mesh).unwrap();
        let mut edges = triangles.edges().iter();
        edges.any(|ends| *ends == [1, 3])
    };
    let before = cut(&changed);
    assert_eq!(cut(&Flip.apply(&changed).unwrap()), before);
    for side in 0..4 {
        for distance in [-0.1, 0.1] {
            let mut moved = changed.clone();
            moved.positions_mut()[side].x += distance;
            assert_eq!(cut(&moved), before);
        }
    }
}

#[test]
fn an_edge_that_is_away_from_faces_cuts_nothing() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [5.0, 0.0, 0.0],
        [6.0, 0.0, 0.0],
    ];
    let apart = all(mesh(&points, &[&[0, 1, 2, 3]], &[[4, 5]]));
    assert!(SplitByEdges.apply(&apart).is_err());
}

#[test]
fn vertices_on_the_same_side_are_not_connected() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 2.0, 0.0],
        [0.0, 2.0, 0.0],
    ];
    let flat = mesh(&points, &[&[0, 1, 2, 3, 4]], &[]);
    for turn in 0_u8..50 {
        let turn = f32::from(turn);
        let turn = Quat::from_euler(EulerRot::XYZ, turn * 0.37, turn, 0.3);
        let mut turned = flat.clone();
        for place in turned.positions_mut() {
            *place = turn * *place;
        }
        let side = select(turned.clone(), Domain::Vertex, |it| [0, 2].contains(&it));
        assert!(ConnectPairs.apply(&side).is_err());
        let across = select(turned, Domain::Vertex, |it| [1, 4].contains(&it));
        let across = ConnectPairs.apply(&across).unwrap();
        assert_eq!(across.count(Domain::Face), 2);
    }
}

#[test]
fn a_chosen_diagonal_is_not_a_border() {
    let one = select(grid(4), Domain::Face, |face| face == 5);
    let changed = ChangeDiagonal.apply(&one).unwrap();
    let flat = DissolveFlat::default().apply(&all(changed)).unwrap();
    assert_eq!(flat.count(Domain::Face), 1);
}

/// The edge between two places.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `one` - Where an end is.
/// * `other` - Where the other end is.
fn between(mesh: &EditMesh, one: Vec3, other: Vec3) -> u32 {
    let ends = [one, other];
    let is_it = |edge: &[u32; 2]| edge.iter().all(|end| ends.contains(&mesh.position(*end)));
    mesh.edges().iter().position(is_it).unwrap() as u32
}

#[test]
fn a_surface_is_built_point_by_point() {
    let mesh = grid(1);
    let border = between(&mesh, Vec3::X, Vec3::new(1.0, 0.0, 1.0));
    let build = |edge: u32, point: Vec3| BuildFace {
        edge,
        point,
        ..BuildFace::default()
    };
    let triangle = build(border, Vec3::new(2.0, 0.0, 0.5));
    let triangle = triangle.apply(&mesh).unwrap();
    assert_eq!(counts(&triangle), [5, 6, 2]);
    assert!(triangle.face_normal(1).y > 0.99);
    let side = between(&triangle, Vec3::X, Vec3::new(2.0, 0.0, 0.5));
    let point = Vec3::new(2.0, 0.0, 0.0);
    let joined = build(side, point).apply(&triangle).unwrap();
    assert_eq!(counts(&joined), [6, 7, 2]);
    assert_eq!(sides(&joined), [4, 4]);
    let apart = BuildFace {
        joins_triangles: false,
        ..build(side, point)
    };
    assert_eq!(counts(&apart.apply(&triangle).unwrap()), [6, 8, 3]);
    let hollow = build(side, Vec3::new(0.5, 0.0, -0.5));
    assert_eq!(counts(&hollow.apply(&triangle).unwrap()), [6, 8, 3]);
    assert!(build(border, Vec3::ONE).apply(&triangle).is_err());
    assert!(build(99, Vec3::ONE).apply(&triangle).is_err());
    assert!(build(side, Vec3::X).apply(&triangle).is_err());
    let other_corner = Vec3::new(1.0, 0.0, 1.0);
    assert!(build(side, other_corner).apply(&triangle).is_err());
}

#[test]
fn a_face_is_built_on_a_vertex_that_is_there() {
    let removed = RemoveElement {
        what: Elements::Faces,
        element: 0,
    };
    let open = removed.apply(&cube()).unwrap();
    assert_eq!(counts(&open), [8, 12, 5]);
    let topology = edit_mesh_types::Topology::new(&open);
    let mut edges = 0..12;
    let edge = edges.find(|edge| topology.edge_corners(*edge).len() == 1);
    let edge = edge.unwrap();
    let ends = open.edges()[edge as usize];
    let is_beside = |other: &u32| {
        let there = open.edges()[*other as usize];
        *other != edge && topology.edge_corners(*other).len() == 1 && there.contains(&ends[0])
    };
    let other = (0..12).find(is_beside).unwrap();
    let there = open.edges()[other as usize];
    let point = if there[0] == ends[0] {
        there[1]
    } else {
        there[0]
    };
    let build = BuildFace {
        edge,
        point: open.position(point),
        ..BuildFace::default()
    };
    let built = build.apply(&open).unwrap();
    assert_eq!(counts(&built), [8, 13, 6]);
}

#[test]
fn an_edge_alone_gets_a_face_that_the_user_sees() {
    let line = mesh(&[[0.0; 3], [1.0, 0.0, 0.0]], &[], &[[0, 1]]);
    for direction in [Vec3::NEG_Y, Vec3::Y] {
        let build = BuildFace {
            edge: 0,
            point: Vec3::Z,
            direction,
            ..BuildFace::default()
        };
        let built = build.apply(&line).unwrap();
        assert_eq!(counts(&built), [3, 3, 1]);
        assert!(built.face_normal(0).dot(direction) < -0.99);
    }
}

#[test]
fn an_element_is_moved_or_removed_whatever_is_selected() {
    let place = PlaceVertex {
        vertex: 3,
        point: Vec3::splat(9.0),
    };
    let moved = place.apply(&all(cube())).unwrap();
    assert_eq!(moved.position(3), Vec3::splat(9.0));
    assert_eq!(moved.position(2), cube().position(2));
    let remove = |what, element| RemoveElement { what, element };
    let mesh = all(cube());
    let after = |what| counts(&remove(what, 0).apply(&mesh).unwrap());
    assert_eq!(after(Elements::Vertices), [7, 9, 3]);
    assert_eq!(after(Elements::Edges), [8, 11, 4]);
    assert_eq!(after(Elements::Faces), [8, 12, 5]);
    assert!(remove(Elements::Faces, 6).apply(&mesh).is_err());
    let mut hidden = mesh.clone();
    for (domain, what) in [
        (Domain::Vertex, Elements::Vertices),
        (Domain::Edge, Elements::Edges),
        (Domain::Face, Elements::Faces),
    ] {
        hidden.values_mut::<bool>(domain, names::HIDDEN)[0] = true;
        assert!(remove(what, 0).apply(&hidden).is_err());
        assert!(remove(what, 1).apply(&hidden).is_ok());
    }
}

#[test]
fn a_full_turn_in_few_steps_has_no_copy_over_the_first_one() {
    let points = [[2.0, 0.0, 0.0], [3.0, 0.0, 0.0], [3.0, 1.0, 0.0]];
    let mesh = all(mesh(&points, &[&[0, 1, 2]], &[]));
    for steps in [2, 1] {
        let turn = Spin {
            steps,
            copies: true,
            angle: TAU,
            ..Spin::default()
        };
        let turned = turn.apply(&mesh).unwrap();
        assert_eq!(counts(&turned), [3, 3, 1].map(|it| it * steps as usize));
        assert_eq!(Selection::of(&turned).elements(Domain::Face).count(), 1);
    }
}
