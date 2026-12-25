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
