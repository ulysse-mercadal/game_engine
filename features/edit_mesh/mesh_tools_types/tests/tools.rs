use edit_mesh_types::{Domain, EditMesh, Relief, Topology, names, newell_normal};
use glam::{Vec2, Vec3};
use mesh_testing::{assert_ball, cube, grid, mesh, volume};
use mesh_tools_types::{
    Bevel, BevelTarget, FaceMerger, FlatFace, collapse, keep_faces, smooth, split,
    triangulate_faces, weld,
};

/// The mesh with its edges or its vertices cut.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `settings` - The settings.
/// * `weight` - Gives for each element the part of the width that it gets.
fn bevel(mesh: &EditMesh, settings: &Bevel, weight: impl Fn(u32) -> f32) -> EditMesh {
    let beveled = mesh_tools_types::bevel(mesh, settings, weight);
    beveled.expect("it is not too large").mesh
}

const ROUND: Bevel = Bevel {
    target: BevelTarget::Edges,
    width: 0.25,
    segments: 1,
    profile: 0.5,
    is_clamped: true,
};

/// Each corner of the round cube is a part of a sphere.
#[test]
fn a_cube_gets_round_edges() {
    let cube = cube();
    for segments in 1..=6 {
        let settings = Bevel { segments, ..ROUND };
        let round = bevel(&cube, &settings, |_| 1.0);
        assert_ball(&round);
        assert!(
            volume(&round) < 8.0 && volume(&round) > 7.3,
            "{}",
            volume(&round)
        );
        for position in round.positions() {
            let from_box = position.abs() - Vec3::splat(0.75);
            let distance = from_box.max(Vec3::ZERO).length();
            assert!(
                (distance - 0.25).abs() < 0.004,
                "{position} is at {distance}"
            );
        }
    }
    let counts = |segments| bevel(&cube, &Bevel { segments, ..ROUND }, |_| 1.0).count(Domain::Face);
    assert_eq!(counts(1), 6 + 12 + 8);
    assert_eq!(counts(2), 6 + 12 * 2 + 8 * 3);
    assert_eq!(counts(3), 6 + 12 * 3 + 8 * (3 + 3 + 1));
}

#[test]
fn a_bevel_can_be_flat_or_keep_the_edge() {
    let cube = cube();
    let volume = |profile| {
        let settings = Bevel {
            profile,
            segments: 4,
            ..ROUND
        };
        let round = bevel(&cube, &settings, |_| 1.0);
        assert_ball(&round);
        volume(&round)
    };
    let cut = self::volume(&bevel(&cube, &ROUND, |_| 1.0));
    assert!((volume(0.25) - cut).abs() < 0.01);
    assert!(volume(0.25) < volume(0.5) && volume(0.5) < volume(0.9));
}

#[test]
fn some_edges_can_be_cut_alone() {
    let cube = cube();
    for count in 1..12 {
        for segments in [1, 2, 3] {
            let settings = Bevel { segments, ..ROUND };
            let cut = bevel(&cube, &settings, |edge| f32::from(edge < count));
            assert_ball(&cut);
            assert!(volume(&cut) < 8.0 && volume(&cut) > 7.3);
        }
    }
    let one = bevel(&cube, &ROUND, |edge| f32::from(edge == 0));
    assert_eq!(one.count(Domain::Face), 7);
    assert_eq!(one.count(Domain::Vertex), 10);
}

#[test]
fn corners_can_be_cut() {
    let cube = cube();
    for segments in [1, 2, 3, 4] {
        let settings = Bevel {
            target: BevelTarget::Vertices,
            segments,
            ..ROUND
        };
        let cut = bevel(&cube, &settings, |_| 1.0);
        assert_ball(&cut);
        assert!(volume(&cut) < 8.0 && volume(&cut) > 7.9);
        let one = bevel(&cube, &settings, |vertex| f32::from(vertex == 3));
        assert_ball(&one);
    }
}

#[test]
fn a_wide_bevel_stops_where_faces_meet() {
    let settings = Bevel {
        width: 50.0,
        segments: 2,
        ..ROUND
    };
    let ball = bevel(&cube(), &settings, |_| 1.0);
    assert!(
        ball.positions().iter().all(|it| it.length() < 1.05),
        "a ball in the cube"
    );
}

#[test]
fn nothing_to_cut_changes_nothing() {
    let cube = cube();
    assert_eq!(bevel(&cube, &ROUND, |_| 0.0), cube);
}

#[test]
fn a_line_cut_in_a_flat_mesh_keeps_its_texture() {
    let grid = grid(4);
    let line = |edge: u32| {
        let ends = grid.edges()[edge as usize].map(|end| grid.position(end));
        f32::from(ends.iter().all(|end| end.x == 2.0))
    };
    for segments in [1, 2, 3] {
        let cut = bevel(&grid, &Bevel { segments, ..ROUND }, line);
        assert_eq!(cut.count(Domain::Face) as u32, 16 + 4 * segments);
        let corners = 0..cut.count(Domain::Corner) as u32;
        for corner in corners {
            let position = cut.position(cut.corner_vertex(corner));
            let uv: Vec2 = cut.value(Domain::Corner, names::UV, corner);
            assert!(position.y.abs() < 1e-5);
            assert!(
                uv.distance(Vec2::new(position.x, position.z)) <= 0.26,
                "{uv} {position}"
            );
        }
    }
}

#[test]
fn vertices_at_the_same_place_are_merged() {
    let cube = cube();
    let mut apart = edit_mesh_types::MeshBuilder::new(&cube);
    for face in 0..6 {
        let start = face * 4;
        for vertex in cube.face(face).vertices() {
            apart.copy_vertex(vertex);
        }
        let corners = cube.face(face).indices();
        let corners = (start..).zip(corners.map(edit_mesh_types::Mix::copy));
        apart.face(corners, edit_mesh_types::Mix::copy(face));
    }
    let apart = apart.finish();
    assert_eq!(apart.count(Domain::Vertex), 24);
    let whole = weld(&apart, 1e-4, |_| true);
    assert_eq!(whole.count(Domain::Vertex), 8);
    assert_ball(&whole);
    assert_eq!(
        weld(&apart, 1e-4, |vertex| vertex < 4).count(Domain::Vertex),
        24
    );
    assert_eq!(weld(&cube, 10.0, |_| true).count(Domain::Face), 0);
}

#[test]
fn faces_are_cut_in_triangles() {
    let triangles = triangulate_faces(&cube(), |_| true);
    assert_eq!(triangles.count(Domain::Face), 12);
    assert_ball(&triangles);
    assert!((volume(&triangles) - 8.0).abs() < 1e-4);
    assert_eq!(
        triangulate_faces(&cube(), |face| face == 0).count(Domain::Face),
        7
    );
}

#[test]
fn faces_are_removed_with_what_only_they_had() {
    let one = keep_faces(&cube(), |face| face == 2);
    assert_eq!(one.count(Domain::Vertex), 4);
    assert_eq!(one.count(Domain::Edge), 4);
    let five = keep_faces(&cube(), |face| face != 2);
    assert_eq!(five.count(Domain::Vertex), 8);
    assert_eq!(five.count(Domain::Edge), 12);
}

#[test]
fn smoothing_makes_a_mesh_smaller() {
    let mut mesh = cube();
    smooth(&mut mesh, |vertex| f32::from(vertex != 0), 2);
    assert_eq!(mesh.position(0), cube().position(0));
    assert!(volume(&mesh) < 4.0);
}

#[test]
fn a_bevel_that_is_too_large_is_refused() {
    let settings = Bevel {
        segments: 100,
        ..ROUND
    };
    assert!(mesh_tools_types::bevel(&grid(60), &settings, |_| 1.0).is_none());
}

#[test]
fn vertices_without_a_face_are_kept() {
    let loose = EditMesh::new(vec![Vec3::ZERO; 2], &[], &[]).unwrap();
    assert_eq!(keep_faces(&loose, |_| false).count(Domain::Vertex), 2);
}

/// The area of a flat mesh that faces up.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn flat_area(mesh: &EditMesh) -> f32 {
    let faces = mesh.faces().map(|face| {
        let points = face.vertices().map(|vertex| mesh.position(vertex));
        newell_normal(points).y / 2.0
    });
    faces.sum()
}

#[test]
fn faces_that_are_merged_never_get_a_hole() {
    let mesh = grid(3);
    let topology = Topology::new(&mesh);
    let mut merger = FaceMerger::new(&mesh, &topology);
    let middle = 4;
    let may_go = |edge: u32| topology.edge_faces(edge).all(|face| face != middle);
    for edge in 0..mesh.count(Domain::Edge) as u32 {
        if may_go(edge) {
            merger.merge(edge, may_go);
        }
    }
    let result = merger.finish(|_, _, _| false);
    assert_eq!(result.count(Domain::Face), 3);
    assert_eq!(flat_area(&result), 9.0);
}

#[test]
fn vertices_that_nothing_needs_leave_merged_faces() {
    let mesh = grid(4);
    let topology = Topology::new(&mesh);
    let mut merger = FaceMerger::new(&mesh, &topology);
    for edge in 0..mesh.count(Domain::Edge) as u32 {
        merger.merge(edge, |_| true);
    }
    let result = merger.finish(|_, _, _| true);
    assert_eq!(result.count(Domain::Face), 1);
    assert_eq!(result.count(Domain::Edge), 3, "a face keeps three sides");
}

/// The directions of the whole mesh are only computed once.
#[test]
fn many_parts_with_chosen_normals_are_split_quickly() {
    /// How many times longer it can take than without these directions.
    const LONGER: u32 = 40;
    let count = 4000;
    let square = [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 1.0, 0.0), Vec3::Y];
    let places = (0..count).flat_map(|index| square.map(|it| it + Vec3::X * 2.0 * index as f32));
    let faces: Vec<_> = (0..count)
        .map(|index| (0..4).map(|side| index * 4 + side).collect())
        .collect();
    let plain = EditMesh::new(places.collect(), &faces, &[]).unwrap();
    let chosen = Vec3::new(0.6, 0.0, 0.8);
    let mut bent = plain.clone();
    let corners = 0..bent.count(Domain::Corner) as u32;
    bent.set_normals(
        &Topology::new(&plain),
        corners.map(|corner| (corner, Some(chosen))),
    );
    let parts: Vec<_> = (0..count * 4).map(|vertex| vertex / 4).collect();
    let timed = |mesh: &EditMesh| {
        let start = std::time::Instant::now();
        let pieces = split(mesh, &parts);
        (pieces, start.elapsed())
    };
    let ((_, short), (pieces, long)) = (timed(&plain), timed(&bent));
    assert_eq!(pieces.len(), count as usize);
    for piece in &pieces {
        let normals = piece.corner_normals(&Topology::new(piece));
        assert!(normals.iter().all(|it| it.distance(chosen) < 1e-4));
    }
    assert!(long < short * LONGER, "{long:?} instead of {short:?}");
}

/// A face with a vertex in the middle of a straight side, and two squares on the other side of it.
fn straight_side() -> EditMesh {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [2.0, -1.0, 0.0],
    ];
    let mut mesh = mesh(
        &points,
        &[&[0, 1, 2, 3, 4], &[0, 5, 6, 1], &[1, 6, 7, 2]],
        &[],
    );
    let places = mesh.corner_vertices().into_iter();
    let places: Vec<_> = places.map(|it| mesh.position(it).truncate()).collect();
    mesh.set_values(Domain::Corner, names::UV, places).unwrap();
    mesh
}

/// Cuts the edges between vertices of a mesh with a width of 0.1.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `line` - The vertices that have the edges at both ends.
fn cut_line(mesh: &EditMesh, line: &[u32]) -> EditMesh {
    let settings = Bevel {
        width: 0.1,
        ..ROUND
    };
    bevel(mesh, &settings, |edge| {
        let ends = mesh.edges()[edge as usize];
        f32::from(ends.iter().all(|end| line.contains(end)))
    })
}

/// Checks that the first face of a mesh has a corner at a place, with the texture of this place.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `place` - The place.
fn assert_corner(mesh: &EditMesh, place: Vec3) {
    let mut corners = mesh.face(0).indices();
    let found = corners.find(|it| mesh.position(mesh.corner_vertex(*it)).distance(place) < 1e-4);
    let points: Vec<_> = mesh
        .face(0)
        .vertices()
        .map(|it| mesh.position(it))
        .collect();
    let found = found.unwrap_or_else(|| panic!("no corner at {place}: {points:?}"));
    let uv: Vec2 = mesh.value(Domain::Corner, names::UV, found);
    assert!(uv.distance(place.truncate()) < 1e-4, "{uv} at {place}");
}

#[test]
fn a_bevel_keeps_its_width_in_the_middle_of_a_straight_side() {
    let cut = cut_line(&straight_side(), &[0, 1, 2]);
    assert_corner(&cut, Vec3::new(1.0, 0.1, 0.0));
    assert_eq!(cut.count(Domain::Face), 5);
}

#[test]
fn a_bevel_keeps_its_width_where_it_stops_on_a_straight_side() {
    let cut = cut_line(&straight_side(), &[0, 1]);
    assert_corner(&cut, Vec3::new(1.0, 0.1, 0.0));
    assert_eq!(cut.count(Domain::Face), 4);
}

/// Both faces share the vertex where the line stops, so it stays on the line.
#[test]
fn a_bevel_between_two_straight_sides_ends_in_a_point() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [2.0, -1.0, 0.0],
    ];
    let both = mesh(&points, &[&[0, 1, 2, 3, 4], &[2, 1, 0, 5, 6]], &[]);
    let cut = cut_line(&both, &[0, 1]);
    let tip = Vec3::new(1.1, 0.0, 0.0);
    let mut places = cut.positions().iter();
    assert!(
        places.any(|it| it.distance(tip) < 1e-4),
        "{:?}",
        cut.positions()
    );
}

/// The corners of the first face, once some edges are cut with a width of 0.5 that can be smaller.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `edges` - The vertices of each of these edges, the lowest first.
fn clamped_corners(mesh: &EditMesh, edges: &[[u32; 2]]) -> Vec<Vec3> {
    let settings = Bevel {
        width: 0.5,
        ..ROUND
    };
    let is_cut = |edge: u32| {
        let [a, b] = mesh.edges()[edge as usize];
        edges.contains(&[a.min(b), a.max(b)])
    };
    let cut = bevel(mesh, &settings, |edge| f32::from(is_cut(edge)));
    let corners = cut.face(0).vertices();
    corners.map(|it| cut.position(it)).collect()
}

/// The first face is thin, and only the middle of its side is cut.
#[test]
fn a_wide_bevel_stops_at_the_other_side_of_a_thin_face() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [3.0, 0.0, 0.0],
        [3.0, 0.1, 0.0],
        [0.0, 0.1, 0.0],
        [0.0, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [2.0, -1.0, 0.0],
        [3.0, -1.0, 0.0],
    ];
    let faces: [&[u32]; 4] = [
        &[0, 1, 2, 3, 4, 5],
        &[0, 6, 7, 1],
        &[1, 7, 8, 2],
        &[2, 8, 9, 3],
    ];
    let corners = clamped_corners(&mesh(&points, &faces, &[]), &[[1, 2]]);
    let highest = corners.iter().map(|it| it.y).fold(0.0, f32::max);
    assert!((highest - 0.1).abs() < 1e-4, "{corners:?}");
}

/// The other side of the first face comes close to the vertex between both edges that are cut.
#[test]
fn a_wide_bevel_stops_at_a_corner_in_front_of_a_straight_side() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [1.0, 0.1, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, -1.0, 0.0],
        [1.0, -1.0, 0.0],
        [2.0, -1.0, 0.0],
    ];
    let faces: [&[u32]; 3] = [&[0, 1, 2, 3, 4, 5], &[0, 6, 7, 1], &[1, 7, 8, 2]];
    let corners = clamped_corners(&mesh(&points, &faces, &[]), &[[0, 1], [1, 2]]);
    let in_middle = corners.iter().filter(|it| (it.x - 1.0).abs() < 1e-4);
    let highest = in_middle.map(|it| it.y).fold(0.0, f32::max);
    assert!((highest - 0.1).abs() < 1e-4, "{corners:?}");
}

/// Both sides of the first face come to each other, so each one has half of the space.
#[test]
fn a_wide_bevel_shares_a_thin_face_between_its_sides() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [3.0, 0.0, 0.0],
        [3.0, 0.1, 0.0],
        [2.0, 0.1, 0.0],
        [1.0, 0.1, 0.0],
        [0.0, 0.1, 0.0],
        [1.0, -1.0, 0.0],
        [2.0, -1.0, 0.0],
        [1.0, 1.0, 0.0],
        [2.0, 1.0, 0.0],
    ];
    let faces: [&[u32]; 3] = [&[0, 1, 2, 3, 4, 5, 6, 7], &[1, 8, 9, 2], &[5, 11, 10, 6]];
    let corners = clamped_corners(&mesh(&points, &faces, &[]), &[[1, 2], [5, 6]]);
    let in_middle = corners.iter().filter(|it| (0.5..2.5).contains(&it.x));
    let heights: Vec<_> = in_middle.map(|it| it.y).collect();
    let is_shared = heights.iter().all(|it| (it - 0.05).abs() < 1e-4);
    assert!(heights.len() == 4 && is_shared, "{corners:?}");
}

/// A face with many sides, that has a square on the other side of each one. Its texture is as large as
/// it is.
///
/// # Arguments
///
/// * `count` - The number of sides.
/// * `radius` - Gives how far each corner is from the center.
fn round_face(count: u32, radius: impl Fn(u32) -> f32) -> EditMesh {
    let around = |height: f32| {
        let radius = &radius;
        (0..count).map(move |index| {
            let angle = index as f32 / count as f32 * std::f32::consts::TAU;
            (Vec2::from_angle(angle) * radius(index)).extend(height)
        })
    };
    let sides = (0..count).map(|index| {
        let next = (index + 1) % count;
        vec![next, index, index + count, next + count]
    });
    let faces: Vec<_> = std::iter::once((0..count).collect()).chain(sides).collect();
    let places = around(0.0).chain(around(-1.0)).collect();
    let mut mesh = EditMesh::new(places, &faces, &[]).unwrap();
    let places = mesh.corner_vertices().into_iter();
    let places: Vec<_> = places.map(|it| mesh.position(it).truncate()).collect();
    mesh.set_values(Domain::Corner, names::UV, places).unwrap();
    mesh
}

/// Its corners are almost flat, and those of a face that goes in and out are not.
#[test]
fn a_bevel_around_a_dense_circle_is_quick() {
    /// How many times longer it can take than around a face without flat corners.
    const LONGER: u32 = 12;
    const COUNT: u32 = 3000;
    let settings = Bevel {
        is_clamped: false,
        ..ROUND
    };
    let timed = |mesh: &EditMesh| {
        let start = std::time::Instant::now();
        let is_around = |edge: u32| mesh.edges()[edge as usize].iter().all(|end| *end < COUNT);
        let cut = bevel(mesh, &settings, |edge| f32::from(is_around(edge)));
        (cut, start.elapsed())
    };
    let (_, short) = timed(&round_face(COUNT, |index| 1.0 + (index % 2) as f32 * 0.1));
    let (cut, long) = timed(&round_face(COUNT, |_| 1.0));
    for corner in cut.face(0).indices() {
        let place = cut.position(cut.corner_vertex(corner)).truncate();
        let uv: Vec2 = cut.value(Domain::Corner, names::UV, corner);
        assert!((place.length() - 0.75).abs() < 1e-3, "{place}");
        assert!(uv.distance(place) < 1e-3, "{uv} at {place}");
    }
    assert!(long < short * LONGER, "{long:?} instead of {short:?}");
}

#[test]
fn a_vertex_does_not_slide_along_an_edge_without_length() {
    let points = [
        [10.0, 10.0, 0.0],
        [12.0, 10.0, 0.0],
        [12.0, 12.0, 0.0],
        [12.0, 12.0, 0.0],
        [10.0, 12.0, 0.0],
    ];
    let face = mesh(&points, &[&[0, 1, 2, 3, 4]], &[]);
    let settings = Bevel {
        target: BevelTarget::Vertices,
        width: 0.1,
        is_clamped: false,
        ..ROUND
    };
    let cut = bevel(&face, &settings, |vertex| f32::from(vertex == 2));
    for place in cut.positions() {
        let is_near = (place.truncate() - Vec2::splat(11.0)).abs().max_element() < 1.001;
        assert!(is_near, "{place}");
    }
}

#[test]
fn values_that_change_evenly_are_right_inside_of_a_hollow_face() {
    let around = [
        [0.0, 0.0],
        [3.0, 0.0],
        [3.0, 3.0],
        [2.0, 3.0],
        [2.0, 1.0],
        [1.0, 1.0],
        [1.0, 3.0],
        [0.0, 3.0],
    ];
    let around = around.map(|it| Vec2::from(it).extend(0.0));
    let face = FlatFace::new(&around);
    for point in [[0.5, 2.8], [2.5, 2.5], [0.2, 0.1], [1.5, 0.99]] {
        let point = Vec2::from(point).extend(0.0);
        let weights = face.weights(face.flatten(point));
        assert!(weights.iter().all(|weight| *weight >= 0.0), "{weights:?}");
        let total: f32 = weights.iter().sum();
        let places = around
            .iter()
            .zip(&weights)
            .map(|(it, weight)| *it * *weight);
        let found = places.sum::<Vec3>() / total;
        assert!(found.distance(point) < 1e-4, "{found} instead of {point}");
    }
}

/// How many rows of a grid can change, from the first one.
const TAKEN_ROWS: f32 = 2.0;

/// The faces of a mesh after the rows that can change.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn far_faces(mesh: &EditMesh) -> Vec<u32> {
    let faces = 0..mesh.count(Domain::Face) as u32;
    let faces = faces.filter(|face| mesh.face_center(*face).z > TAKEN_ROWS);
    faces.collect()
}

/// Removes half of the triangles of the first rows.
///
/// # Arguments
///
/// * `mesh` - A grid.
fn collapse_near(mesh: &EditMesh) -> EditMesh {
    let far = far_faces(mesh);
    let result = collapse(mesh, 0.5, false, |face| !far.contains(&face));
    assert!(result.count(Domain::Vertex) < mesh.count(Domain::Vertex));
    result
}

#[test]
fn faces_that_are_not_taken_stay_whole_next_to_those_that_collapse() {
    let mut mesh = grid(6);
    for place in mesh.positions_mut() {
        place.y = (place.x * 3.0 + place.z * 5.0).sin() * 0.2;
    }
    let result = collapse_near(&mesh);
    let places = |mesh: &EditMesh, face: u32| {
        let places = mesh.face(face).vertices().map(|it| mesh.position(it));
        let mut places: Vec<_> = places.map(|it| it.to_array()).collect();
        places.sort_by(|one, other| one.partial_cmp(other).unwrap());
        places
    };
    let left = 0..result.count(Domain::Face) as u32;
    let left: Vec<_> = left.map(|face| places(&result, face)).collect();
    let far = far_faces(&mesh).into_iter();
    let lost: Vec<_> = far
        .filter(|face| !left.contains(&places(&mesh, *face)))
        .collect();
    assert!(lost.is_empty(), "these faces were cut: {lost:?}");
}

#[test]
fn corners_that_do_not_collapse_keep_their_light_and_their_details() {
    let mut mesh = grid(6);
    mesh.remove_values(Domain::Corner, names::UV);
    let faces = mesh.count(Domain::Face);
    mesh.set_values(Domain::Face, names::SMOOTH, vec![true; faces])
        .unwrap();
    let corners = mesh.count(Domain::Corner);
    let mut relief = Relief::flat(corners, 1);
    let points = corners * Relief::points(1);
    relief.set_offsets(1, vec![Vec3::Z; points]);
    mesh.set_relief(Some(relief)).unwrap();
    let topology = Topology::new(&mesh);
    let center = |mesh: &EditMesh, topology: &Topology, corner: u32| {
        mesh.face_center(topology.corner_face(corner))
    };
    let chosen = (0..corners as u32).map(|corner| {
        let away = mesh.position(mesh.corner_vertex(corner)) - center(&mesh, &topology, corner);
        (corner, Some(Vec3::Y + away))
    });
    let chosen: Vec<_> = chosen.collect();
    mesh.set_normals(&topology, chosen);
    let result = collapse_near(&mesh);
    let topology = Topology::new(&result);
    let normals = result.corner_normals(&topology);
    let relief = result.relief().unwrap();
    for face in far_faces(&result) {
        for corner in result.face(face).indices() {
            let place = result.position(result.corner_vertex(corner));
            let wanted = (Vec3::Y + place - center(&result, &topology, corner)).normalize();
            let found = normals[corner as usize];
            assert!(
                found.distance(wanted) < 1e-3,
                "{found} instead of {wanted} at {place}"
            );
            let first = corner as usize * Relief::points(1);
            assert_eq!(relief.offsets(1)[first], Vec3::Z, "at {place}");
        }
    }
}
