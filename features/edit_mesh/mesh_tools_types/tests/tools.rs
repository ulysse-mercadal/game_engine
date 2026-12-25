use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Vec2, Vec3};
use mesh_tools_types::{Bevel, BevelTarget, bevel, keep_faces, smooth, triangulate_faces, weld};

/// From -1 to 1 on each axis.
fn cube() -> EditMesh {
    let positions = (0..8).map(|index| {
        let side = |axis: u32| if index >> axis & 1 == 1 { 1.0 } else { -1.0 };
        Vec3::new(side(0), side(1), side(2))
    });
    let faces = [
        vec![0, 2, 3, 1],
        vec![4, 5, 7, 6],
        vec![0, 1, 5, 4],
        vec![2, 6, 7, 3],
        vec![0, 4, 6, 2],
        vec![1, 3, 7, 5],
    ];
    EditMesh::new(positions.collect(), &faces, &[]).unwrap()
}

/// Flat squares, facing up, with texture coordinates that follow the positions.
fn grid(size: u32) -> EditMesh {
    let positions =
        (0..=size).flat_map(|z| (0..=size).map(move |x| Vec3::new(x as f32, 0.0, z as f32)));
    let index = |x: u32, z: u32| z * (size + 1) + x;
    let faces = (0..size).flat_map(|z| {
        (0..size).map(move |x| {
            vec![
                index(x, z),
                index(x, z + 1),
                index(x + 1, z + 1),
                index(x + 1, z),
            ]
        })
    });
    let mut mesh = EditMesh::new(positions.collect(), &faces.collect::<Vec<_>>(), &[]).unwrap();
    let uv = (0..mesh.count(Domain::Corner) as u32).map(|corner| {
        let position = mesh.position(mesh.corner_vertex(corner));
        Vec2::new(position.x, position.z)
    });
    let uv: Vec<_> = uv.collect();
    mesh.values_mut(Domain::Corner, names::UV)
        .copy_from_slice(&uv);
    mesh
}

fn volume(mesh: &EditMesh) -> f32 {
    let parts = mesh.faces().map(|face| {
        let points: Vec<_> = face
            .vertices()
            .map(|vertex| mesh.position(vertex))
            .collect();
        let sides = points.windows(2).skip(1);
        sides
            .map(|side| points[0].dot(side[0].cross(side[1])))
            .sum::<f32>()
            / 6.0
    });
    parts.sum()
}

/// Every edge has two faces that turn the same way, and there is no hole.
fn assert_closed(mesh: &EditMesh) {
    let topology = Topology::new(mesh);
    for edge in 0..mesh.count(Domain::Edge) as u32 {
        let starts = topology.edge_corners(edge).iter();
        let starts: Vec<_> = starts.map(|corner| mesh.corner_vertex(*corner)).collect();
        assert_eq!(
            starts.len(),
            2,
            "the edge {edge} has {} faces",
            starts.len()
        );
        assert_ne!(
            starts[0], starts[1],
            "the faces of the edge {edge} turn the same way"
        );
    }
    let count = |domain| mesh.count(domain) as i32;
    assert_eq!(
        count(Domain::Vertex) - count(Domain::Edge) + count(Domain::Face),
        2
    );
}

const ROUND: Bevel = Bevel {
    target: BevelTarget::Edges,
    width: 0.25,
    segments: 1,
    profile: 0.5,
    is_clamped: true,
};

#[test]
fn a_cube_gets_round_edges() {
    let cube = cube();
    for segments in 1..=6 {
        let settings = Bevel { segments, ..ROUND };
        let round = bevel(&cube, &settings, |_| 1.0);
        assert_closed(&round);
        assert!(
            volume(&round) < 8.0 && volume(&round) > 7.3,
            "{}",
            volume(&round)
        );
        // Each corner of the cube is a part of a sphere.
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
        assert_closed(&round);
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
            assert_closed(&cut);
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
        assert_closed(&cut);
        assert!(volume(&cut) < 8.0 && volume(&cut) > 7.9);
        let one = bevel(&cube, &settings, |vertex| f32::from(vertex == 3));
        assert_closed(&one);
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
    assert_closed(&whole);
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
    assert_closed(&triangles);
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
