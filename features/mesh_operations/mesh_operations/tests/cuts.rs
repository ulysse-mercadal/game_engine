//! Operations that open or cut a surface.

use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Affine3A, Vec2, Vec3};
use mesh_operations::*;
use mesh_testing::{
    all, assert_ball, assert_closed, ball, counts, cube, edge, grid, mesh, select, sides, volume,
};
use mesh_tools_types::{Selection, pick};
use mesh_volumes_types::Volumes;
use modeling_types::Operation;

/// The mesh with some vertices picked one after the other.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `vertices` - The vertices.
fn picked(mesh: EditMesh, vertices: &[u32]) -> EditMesh {
    let mut mesh = select(mesh, Domain::Vertex, |vertex| vertices.contains(&vertex));
    pick(&mut mesh, Domain::Vertex, vertices);
    mesh
}

/// Both meshes in one, with the second one moved and selected.
///
/// # Arguments
///
/// * `first` - The first mesh.
/// * `second` - The second one.
/// * `place` - Where the second one goes.
fn with_selected(first: EditMesh, second: &EditMesh, place: Vec3) -> EditMesh {
    let count = first.count(Domain::Face) as u32;
    let both = first.joined(second, Affine3A::from_translation(place));
    select(both, Domain::Face, |face| face >= count)
}

/// The vertices of the selected edges.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn line(mesh: &EditMesh) -> Vec<[Vec3; 2]> {
    let selection = Selection::of(mesh);
    let edges = selection.elements(Domain::Edge);
    let ends = edges.map(|edge| mesh.edges()[edge as usize].map(|end| mesh.position(end)));
    ends.collect()
}

/// How long the selected edges are.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn length(mesh: &EditMesh) -> f32 {
    line(mesh).iter().map(|[a, b]| a.distance(*b)).sum()
}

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

/// A flat square of 10 meters.
fn floor() -> EditMesh {
    mesh(
        &[
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 10.0],
            [10.0, 0.0, 10.0],
            [10.0, 0.0, 0.0],
        ],
        &[&[0, 1, 2, 3]],
        &[],
    )
}

/// Walls that go through the floor, one after the other.
///
/// # Arguments
///
/// * `line` - The places of the walls on the floor.
fn walls(line: &[[f32; 2]]) -> EditMesh {
    let points = line
        .iter()
        .flat_map(|[x, z]| [[*x, -1.0, *z], [*x, 1.0, *z]]);
    let first = (0..line.len() as u32 - 1).map(|wall| wall * 2);
    let faces: Vec<_> = first.map(|it| [it, it + 1, it + 3, it + 2]).collect();
    let faces: Vec<_> = faces.iter().map(|face| &face[..]).collect();
    mesh(&points.collect::<Vec<_>>(), &faces, &[])
}

/// Cuts the floor with walls. Gives how many parts it has then, and how long its cuts are.
///
/// # Arguments
///
/// * `lines` - The places of the walls on the floor.
fn cut_floor(lines: &[&[[f32; 2]]]) -> (usize, f32) {
    let none = Affine3A::IDENTITY;
    let mut lines = lines.iter().map(|line| walls(line));
    let first = lines.next().unwrap();
    let all = lines.fold(first, |all, line| all.joined(&line, none));
    let walls = area(&all);
    let cut = Intersect
        .apply(&with_selected(floor(), &all, Vec3::ZERO))
        .unwrap();
    assert!((area(&cut) - walls - 100.0).abs() < 1e-2);
    let is_floor = |face: u32| {
        let face = cut.face(face);
        let mut vertices = face.vertices();
        vertices.all(|vertex| cut.position(vertex).y.abs() < 1e-4)
    };
    let faces = 0..cut.count(Domain::Face) as u32;
    let floor = select(cut.clone(), Domain::Face, is_floor);
    let floor = Selection::of(&floor);
    let topology = Topology::new(&cut);
    let long = select(cut.clone(), Domain::Edge, |edge| {
        let mut faces = topology.edge_faces(edge);
        Selection::of(&cut).edges[edge as usize] && faces.any(|face| floor.faces[face as usize])
    });
    (faces.filter(|face| is_floor(*face)).count(), length(&long))
}

/// Checks that no edge has more than two faces.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn assert_surface(mesh: &EditMesh) {
    let topology = Topology::new(mesh);
    let mut edges = 0..mesh.count(Domain::Edge) as u32;
    assert!(edges.all(|edge| topology.edge_corners(edge).len() <= 2));
}

#[test]
fn a_path_goes_across_faces() {
    let flat = picked(grid(3), &[0, 11]);
    let cut = ConnectPath.apply(&flat).unwrap();
    assert!((area(&cut) - 9.0).abs() < 1e-4);
    let straight = grid(3).position(0).distance(grid(3).position(11));
    assert!((length(&cut) - straight).abs() < 1e-4);
    assert!(cut.count(Domain::Face) > 9 + 3);
    let corners = 0..cut.count(Domain::Corner) as u32;
    for corner in corners {
        let place = cut.position(cut.corner_vertex(corner));
        let uv: Vec2 = cut.value(Domain::Corner, names::UV, corner);
        assert!(uv.distance(Vec2::new(place.x, place.z)) < 1e-4);
    }
}

#[test]
fn a_path_stays_closed_around_a_ball() {
    let ball = ball(8);
    let last = ball.count(Domain::Vertex) as u32 - 3;
    for order in [&[0, last][..], &[0, 40, last, 20]] {
        let cut = ConnectPath.apply(&picked(ball.clone(), order)).unwrap();
        assert_ball(&cut);
        assert!(line(&cut).len() > 2);
    }
}

#[test]
fn a_path_follows_edges_and_stops_at_a_gap() {
    let along = ConnectPath.apply(&picked(grid(3), &[0, 3])).unwrap();
    assert_eq!(counts(&along), counts(&grid(3)));
    assert_eq!(line(&along).len(), 3);
    let apart = with_selected(cube(), &cube(), Vec3::X * 5.0);
    assert!(ConnectPath.apply(&picked(apart, &[0, 9])).is_err());
    assert!(ConnectPath.apply(&picked(cube(), &[0])).is_err());
    let unordered = select(cube(), Domain::Vertex, |vertex| vertex < 3);
    assert!(ConnectPath.apply(&unordered).is_err());
}

#[test]
fn a_line_of_edges_is_ripped() {
    let is_middle = |vertex: u32| vertex % 4 == 2;
    let mesh = select(grid(3), Domain::Vertex, is_middle);
    let rip = |offset, fills| Rip { offset, fills };
    let open = rip(Vec3::X, false).apply(&mesh).unwrap();
    assert_eq!(counts(&open), [20, 27, 9]);
    let selection = Selection::of(&open);
    let moved = selection.elements(Domain::Vertex);
    assert!(
        moved
            .map(|vertex| open.position(vertex).x)
            .all(|x| x == 3.0)
    );
    let other = rip(Vec3::NEG_X, false).apply(&mesh).unwrap();
    let selection = Selection::of(&other);
    let moved = selection.elements(Domain::Vertex);
    assert!(
        moved
            .map(|vertex| other.position(vertex).x)
            .all(|x| x == 1.0)
    );
    let filled = rip(Vec3::Y, true).apply(&mesh).unwrap();
    assert_eq!(filled.count(Domain::Face), 9 + 3);
}

#[test]
fn a_slit_inside_of_a_surface_is_ripped_and_filled() {
    let slit = select(grid(4), Domain::Vertex, |vertex| {
        [11, 12, 13].contains(&vertex)
    });
    let filled = Rip {
        offset: Vec3::new(0.0, 0.0, 0.3),
        fills: true,
    };
    let filled = filled.apply(&slit).unwrap();
    assert_eq!(filled.count(Domain::Vertex), 26);
    assert_eq!(
        sides(&filled).iter().filter(|sides| **sides == 3).count(),
        2
    );
    let topology = Topology::new(&filled);
    let edges = 0..filled.count(Domain::Edge) as u32;
    let border = edges.filter(|edge| topology.edge_corners(*edge).len() == 1);
    assert_eq!(border.count(), 16);
}

#[test]
fn a_vertex_is_ripped_with_the_closest_face() {
    let one = select(grid(2), Domain::Vertex, |vertex| vertex == 4);
    let rip = Rip {
        offset: Vec3::new(0.2, 0.0, 0.2),
        fills: false,
    };
    let open = rip.apply(&one).unwrap();
    assert_eq!(open.count(Domain::Vertex), 10);
    let place = open.position(9);
    assert_eq!(place, Vec3::new(1.2, 0.0, 1.2));
    let topology = Topology::new(&open);
    assert_eq!(topology.vertex_faces(9).collect::<Vec<_>>(), [3]);
    let closed = Rip { fills: true, ..rip }.apply(&select(ball(6), Domain::Vertex, |it| it == 20));
    assert_ball(&closed.unwrap());
    let alone = all(mesh(&[[0.0; 3]], &[], &[]));
    assert!(Rip::default().apply(&alone).is_err());
}

#[test]
fn a_vertex_is_extended_along_an_edge() {
    let one = select(cube(), Domain::Vertex, |vertex| vertex == 0);
    let extend = RipExtend {
        offset: Vec3::new(0.5, 0.0, 0.0),
    };
    let longer = extend.apply(&one).unwrap();
    assert_ball(&longer);
    assert_eq!(counts(&longer), [9, 13, 6]);
    assert_eq!(longer.position(8), Vec3::new(-0.5, -1.0, -1.0));
    assert!(edge(&longer, 0, 8) < 13);
}

#[test]
fn faces_are_cut_where_they_cross() {
    let floor = grid(2);
    let wall = mesh(
        &[
            [0.5, -1.0, 0.7],
            [1.5, -1.0, 0.7],
            [1.5, 1.0, 0.7],
            [0.5, 1.0, 0.7],
        ],
        &[&[0, 1, 2, 3]],
        &[],
    );
    let through = Intersect.apply(&with_selected(floor, &wall, Vec3::ZERO));
    assert!((area(&through.unwrap()) - 6.0).abs() < 1e-4);
    let wide = mesh(
        &[
            [-1.0, -1.0, 0.7],
            [3.0, -1.0, 0.7],
            [3.0, 1.0, 0.7],
            [-1.0, 1.0, 0.7],
        ],
        &[&[0, 1, 2, 3]],
        &[],
    );
    let across = Intersect.apply(&with_selected(grid(2), &wide, Vec3::ZERO));
    let across = across.unwrap();
    assert_eq!(across.count(Domain::Face), 4 + 2 + 1);
    assert!((length(&across) - 2.0).abs() < 1e-4);
    assert!((area(&across) - 12.0).abs() < 1e-4);
    let apart = with_selected(cube(), &cube(), Vec3::X * 5.0);
    assert!(Intersect.apply(&apart).is_err());
}

#[test]
fn volumes_that_cross_are_cut_all_around() {
    let place = Vec3::new(1.0, 1.0, 1.0);
    let corner = Intersect
        .apply(&with_selected(cube(), &cube(), place))
        .unwrap();
    assert_closed(&corner);
    assert!((area(&corner) - 48.0).abs() < 1e-3);
    assert!((length(&corner) - 12.0).abs() < 1e-3);
    let balls = with_selected(ball(8), &ball(7), Vec3::new(0.31, 0.27, 0.13));
    let cut = Intersect.apply(&balls).unwrap();
    assert_closed(&cut);
    assert!(line(&cut).len() > 20);
}

#[test]
fn a_hole_inside_of_a_face_gets_links() {
    let mut thin = cube();
    for place in thin.positions_mut() {
        *place *= Vec3::new(0.3, 2.0, 0.3);
    }
    let cut = Intersect
        .apply(&with_selected(cube(), &thin, Vec3::ZERO))
        .unwrap();
    assert_closed(&cut);
    assert!((area(&cut) - 24.0 - 4.0 * 0.6 * 4.0 - 2.0 * 0.36).abs() < 1e-3);
    assert_eq!(line(&cut).len(), 16);
    assert!((length(&cut) - 4.0 * 2.4).abs() < 1e-3);
}

#[test]
fn selected_volumes_are_combined() {
    let place = Vec3::new(1.0, 1.0, 1.0);
    let both = with_selected(cube(), &cube(), place);
    let expected = [
        (Volumes::Difference, 7.0),
        (Volumes::Union, 15.0),
        (Volumes::Intersection, 1.0),
    ];
    for (operation, space) in expected {
        for swaps in [false, true] {
            let result = CombineVolumes { operation, swaps }.apply(&both).unwrap();
            assert_ball(&result);
            assert!((volume(&result) - space).abs() < 1e-3);
        }
    }
    assert!(CombineVolumes::default().apply(&all(cube())).is_err());
    let open = with_selected(grid(2), &cube(), place);
    assert!(CombineVolumes::default().apply(&open).is_err());
}

#[test]
fn lines_of_a_face_are_cut_where_they_meet() {
    let across: &[[f32; 2]] = &[[-1.0, 4.0], [11.0, 4.0]];
    let (parts, long) = cut_floor(&[across, &[[6.0, -1.0], [6.0, 11.0]]]);
    assert_eq!(parts, 4);
    assert!((long - 20.0).abs() < 1e-2);
    let (parts, long) = cut_floor(&[across, &[[6.0, 4.0], [6.0, 11.0]]]);
    assert_eq!(parts, 3);
    assert!((long - 16.0).abs() < 1e-2);
    let square = |x: f32, z: f32, size: f32| {
        let [right, top] = [x + size, z + size];
        [[x, z], [right, z], [right, top], [x, top], [x, z]]
    };
    let (parts, long) = cut_floor(&[&square(2.0, 2.0, 4.0), &square(4.0, 4.0, 4.0)]);
    assert_eq!(parts, 5);
    assert!((long - 32.0).abs() < 1e-2);
    let (parts, long) = cut_floor(&[&square(2.0, 2.0, 3.0), &square(5.0, 2.0, 3.0)]);
    assert_eq!(parts, 4);
    assert!((long - 21.0).abs() < 1e-2);
    let (parts, long) = cut_floor(&[&square(1.0, 1.0, 8.0), &square(3.0, 3.0, 4.0)]);
    assert_eq!(parts, 5);
    assert!((long - 48.0).abs() < 1e-2);
}

#[test]
fn closed_lines_that_touch_at_a_vertex_cut_a_face() {
    let diamond = |x: f32, z: f32| {
        let [low, high] = [z, z + 4.0];
        let middle = z + 2.0;
        [
            [x, low],
            [x + 2.0, middle],
            [x, high],
            [x - 2.0, middle],
            [x, low],
        ]
    };
    let around = 8.0 * 2.0_f32.sqrt();
    let (parts, long) = cut_floor(&[&diamond(5.0, 0.0)]);
    assert_eq!(parts, 3);
    assert!((long - around).abs() < 1e-2);
    let (parts, long) = cut_floor(&[&diamond(5.0, 1.0), &diamond(5.0, 5.0)]);
    assert_eq!(parts, 4);
    assert!((long - 2.0 * around).abs() < 1e-2);
}

#[test]
fn a_path_does_not_leave_a_face() {
    let notched = |shift: f32| {
        let points = [
            [0.0, 0.0],
            [3.0, 0.0],
            [3.0, 2.0],
            [2.0, 2.0 + shift],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0 + shift],
            [0.0, 2.0],
        ];
        let points = points.map(|[x, z]| [x, 0.0, z]);
        mesh(&points, &[&[0, 1, 2, 3, 4, 5, 6, 7]], &[])
    };
    for shift in [0.0, 0.5] {
        assert!(ConnectPath.apply(&picked(notched(shift), &[2, 7])).is_err());
    }
    let inside = ConnectPath.apply(&picked(notched(0.0), &[0, 4])).unwrap();
    assert_eq!(counts(&inside), [8, 9, 2]);
}

#[test]
fn a_vertex_far_from_the_center_is_extended() {
    let mut far = cube();
    for place in far.positions_mut() {
        *place += Vec3::X * 5000.0;
    }
    let one = select(far.clone(), Domain::Vertex, |vertex| vertex == 0);
    let extend = RipExtend {
        offset: Vec3::X * 0.5,
    };
    let longer = extend.apply(&one).unwrap();
    assert_eq!(counts(&longer), [9, 13, 6]);
    assert_eq!(longer.position(0), far.position(0));
}

#[test]
fn each_part_of_a_selection_is_ripped() {
    let apart = select(grid(4), Domain::Vertex, |vertex| [6, 18].contains(&vertex));
    let rip = Rip {
        offset: Vec3::new(0.2, 0.0, 0.2),
        fills: false,
    };
    assert_eq!(rip.apply(&apart).unwrap().count(Domain::Vertex), 27);
    let lines = select(grid(5), Domain::Vertex, |vertex| {
        [1, 4].contains(&(vertex % 6))
    });
    assert_eq!(rip.apply(&lines).unwrap().count(Domain::Vertex), 48);
}

#[test]
fn a_filled_rip_stays_a_surface() {
    for seed in 1..400_u32 {
        let takes =
            |vertex: u32| (vertex + 1).wrapping_mul(seed.wrapping_mul(2654435761)) >> 30 == 0;
        for fills in [false, true] {
            let offset = Vec3::new(0.1, 0.05, 0.02);
            let rip = Rip { offset, fills };
            let flat = rip.apply(&select(grid(5), Domain::Vertex, takes));
            flat.iter().for_each(assert_surface);
            let round = rip.apply(&select(ball(6), Domain::Vertex, takes));
            round.iter().for_each(assert_surface);
            if fills {
                round.iter().for_each(assert_closed);
            }
        }
    }
}

#[test]
fn bent_faces_that_only_come_close_stay_whole() {
    let bent = mesh(
        &[
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 10.0],
            [10.0, 4.0, 10.0],
            [10.0, 0.0, 0.0],
        ],
        &[&[0, 1, 2, 3]],
        &[],
    );
    let both = bent.joined(&floor(), Affine3A::from_translation(Vec3::X * 20.0));
    let mut walls = walls(&[[1.0, 1.0], [2.0, 1.0]]);
    for place in walls.positions_mut() {
        place.y += 3.0;
    }
    let near = walls.joined(
        &self::walls(&[[19.0, 5.0], [31.0, 5.0]]),
        Affine3A::IDENTITY,
    );
    let cut = Intersect
        .apply(&with_selected(both, &near, Vec3::ZERO))
        .unwrap();
    assert_eq!(sides(&cut).iter().filter(|sides| **sides == 3).count(), 0);
}
