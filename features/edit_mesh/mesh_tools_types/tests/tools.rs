use edit_mesh_types::{Domain, EditMesh, Topology, names, newell_normal};
use glam::{Vec2, Vec3};
use mesh_testing::{assert_ball, cube, grid, volume};
use mesh_tools_types::{
    Bevel, BevelTarget, FaceMerger, keep_faces, smooth, triangulate_faces, weld,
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
