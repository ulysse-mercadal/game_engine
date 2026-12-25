//! Operations that repair a mesh, or make it lighter.

use edit_mesh_types::{Domain, EditMesh, newell_normal};
use glam::Vec3;
use mesh_operations::*;
use mesh_testing::{assert_ball, assert_closed, ball, cube, grid, volume};
use mesh_tools_types::{Selection, pick};
use modeling_types::Operation;

/// The mesh with everything selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn all(mesh: EditMesh) -> EditMesh {
    select(mesh, Domain::Vertex, |_| true)
}

/// The mesh with only some elements selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of the elements.
/// * `takes` - Tells whether to select each one.
fn select(mut mesh: EditMesh, domain: Domain, takes: impl Fn(u32) -> bool) -> EditMesh {
    Selection::of_elements(&mesh, domain, takes).write(&mut mesh);
    mesh
}

/// A mesh from points and faces.
///
/// # Arguments
///
/// * `points` - Where the vertices are.
/// * `faces` - The vertices around each face.
/// * `edges` - The edges without a face.
fn mesh(points: &[[f32; 3]], faces: &[&[u32]], edges: &[[u32; 2]]) -> EditMesh {
    let points = points.iter().map(|point| Vec3::from(*point)).collect();
    let faces: Vec<_> = faces.iter().map(|face| face.to_vec()).collect();
    EditMesh::new(points, &faces, edges).unwrap()
}

/// How many vertices, edges and faces a mesh has.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn counts(mesh: &EditMesh) -> [usize; 3] {
    [Domain::Vertex, Domain::Edge, Domain::Face].map(|domain| mesh.count(domain))
}

/// How many sides each face has.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn sides(mesh: &EditMesh) -> Vec<usize> {
    let mut sides: Vec<_> = mesh.faces().map(|face| face.len()).collect();
    sides.sort_unstable();
    sides
}

#[test]
fn loose_elements_leave() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [5.0, 0.0, 0.0],
        [6.0, 0.0, 0.0],
        [9.0, 0.0, 0.0],
    ];
    let mesh = all(mesh(&points, &[&[0, 1, 2]], &[[3, 4]]));
    let clean = DeleteLoose::default().apply(&mesh).unwrap();
    assert_eq!(counts(&clean), [3, 3, 1]);
    assert!(DeleteLoose::default().apply(&clean).is_err());
    let everything = DeleteLoose {
        faces: true,
        ..DeleteLoose::default()
    };
    assert_eq!(counts(&everything.apply(&mesh).unwrap()), [0, 0, 0]);
    let vertices = DeleteLoose {
        edges: false,
        ..DeleteLoose::default()
    };
    assert_eq!(counts(&vertices.apply(&mesh).unwrap()), [5, 4, 1]);
    let one = select(mesh, Domain::Vertex, |vertex| vertex == 5);
    let one = DeleteLoose::default().apply(&one).unwrap();
    assert_eq!(counts(&one), [5, 4, 1]);
}

#[test]
fn only_the_selected_part_is_decimated() {
    let ball = ball(12);
    let is_high = |face: u32| ball.face_center(face).y > 0.0;
    let mesh = select(ball.clone(), Domain::Face, is_high);
    let lighter = DecimateSelected { ratio: 0.3 }.apply(&mesh).unwrap();
    assert_ball(&lighter);
    assert!(lighter.count(Domain::Face) < mesh.count(Domain::Face));
    let low = |mesh: &EditMesh| {
        let low = mesh.positions().iter().filter(|point| point.y < -0.2);
        low.copied().collect::<Vec<_>>()
    };
    assert_eq!(low(&mesh), low(&lighter));
    let same = DecimateSelected { ratio: 1.0 }.apply(&mesh).unwrap();
    assert_eq!(counts(&same), counts(&mesh));
}

#[test]
fn flat_parts_become_one_face_where_they_are_selected() {
    let grid = grid(4);
    let flat = DissolveFlat::default().apply(&all(grid.clone())).unwrap();
    assert_eq!(counts(&flat), [4, 4, 1]);
    let is_left = |face: u32| grid.face_center(face).x < 2.0;
    let mesh = select(grid.clone(), Domain::Face, is_left);
    let half = DissolveFlat::default().apply(&mesh).unwrap();
    assert_eq!(half.count(Domain::Face), 9);
}

#[test]
fn faces_become_flat() {
    let mut bent = cube();
    bent.positions_mut()[7] += Vec3::new(0.3, 0.2, 0.1);
    let height = |mesh: &EditMesh| {
        let heights = mesh.faces().map(|face| {
            let points = face.vertices().map(|vertex| mesh.position(vertex));
            let normal = newell_normal(points.clone()).normalize();
            let heights = points.map(|point| point.dot(normal));
            heights.clone().fold(f32::MIN, f32::max) - heights.fold(f32::MAX, f32::min)
        });
        heights.fold(0.0, f32::max)
    };
    assert!(height(&bent) > 0.05);
    let once = MakePlanar::default().apply(&all(bent.clone())).unwrap();
    let more = MakePlanar {
        repeat: 200,
        ..MakePlanar::default()
    };
    let more = more.apply(&all(bent.clone())).unwrap();
    assert!(height(&once) < height(&bent));
    assert!(height(&more) < 0.001);
    let nothing = MakePlanar {
        factor: 0.0,
        repeat: 1,
    };
    let nothing = nothing.apply(&all(bent.clone())).unwrap();
    assert_eq!(nothing.positions(), bent.positions());
}

#[test]
fn bent_faces_are_cut() {
    let mut bent = cube();
    bent.positions_mut()[7].y += 1.0;
    let cut = SplitNonPlanar::default().apply(&all(bent.clone())).unwrap();
    assert_closed(&cut);
    assert_eq!(sides(&cut), [3, 3, 4, 4, 4, 4, 4]);
    let loose = SplitNonPlanar { angle: 3.0 };
    assert!(loose.apply(&all(bent)).is_err());
}

/// A letter L is cut in two parts that have no corner inside, and a star in few more.
#[test]
fn hollow_faces_are_cut() {
    let points = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [2.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, 2.0, 0.0],
        [0.0, 2.0, 0.0],
    ];
    let letter = all(mesh(&points, &[&[0, 1, 2, 3, 4, 5]], &[]));
    let cut = SplitConcave.apply(&letter).unwrap();
    assert_eq!(cut.count(Domain::Face), 2);
    assert_eq!(cut.count(Domain::Vertex), 6);
    let area = |mesh: &EditMesh| {
        let areas = mesh.faces().map(|face| {
            let points = face.vertices().map(|vertex| mesh.position(vertex));
            newell_normal(points).z / 2.0
        });
        areas.sum::<f32>()
    };
    assert!((area(&cut) - 3.0).abs() < 1e-5);
    assert!(SplitConcave.apply(&cut).is_err());
    assert!(SplitConcave.apply(&all(cube())).is_err());
}

#[test]
fn small_holes_are_filled() {
    let open = |removed: &[u32]| {
        let mesh = select(ball(6), Domain::Face, |face| removed.contains(&face));
        let what = Removed::Faces;
        all(Delete { what }.apply(&mesh).unwrap())
    };
    let small = FillHoles::default().apply(&open(&[14])).unwrap();
    assert_ball(&small);
    assert!((volume(&small) - volume(&ball(6))).abs() < 1e-4);
    let large = open(&[14, 15]);
    let filled = FillHoles { sides: 0 }.apply(&large).unwrap();
    assert_closed(&filled);
    assert!(FillHoles::default().apply(&large).is_err());
    assert!(FillHoles::default().apply(&all(cube())).is_err());
    let part = select(open(&[14]), Domain::Vertex, |vertex| vertex < 10);
    assert!(FillHoles::default().apply(&part).is_err());
}

#[test]
fn edges_without_length_leave() {
    let mut mesh = grid(2);
    let place = mesh.position(4);
    mesh.positions_mut()[5] = place + Vec3::X * 0.00001;
    let clean = DissolveDegenerate::default()
        .apply(&all(mesh.clone()))
        .unwrap();
    assert_eq!(counts(&clean), [8, 11, 4]);
    let other = select(mesh, Domain::Vertex, |vertex| vertex < 4);
    assert!(DissolveDegenerate::default().apply(&other).is_err());
}

/// The vertex 4 is on the side between two triangles: the face without area goes, and the
/// triangle on the other side goes through this vertex.
#[test]
fn faces_without_area_leave_no_hole() {
    let points = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, -1.0, 0.0],
        [1.0, 0.0, 0.0],
    ];
    let faces: [&[u32]; 4] = [&[0, 4, 2], &[4, 1, 2], &[0, 1, 4], &[1, 0, 3]];
    let mesh = all(mesh(&points, &faces, &[]));
    let clean = DissolveDegenerate::default().apply(&mesh).unwrap();
    assert_eq!(counts(&clean), [5, 7, 3]);
    assert_eq!(sides(&clean), [3, 3, 4]);
    assert!(DissolveDegenerate::default().apply(&clean).is_err());
}

/// Every side of a cube with a thin face next to it, one after the other.
#[test]
fn lines_of_thin_faces_leave_a_closed_mesh() {
    let mesh = all(ball(8));
    let cut = LoopCut {
        edge: 20,
        cuts: 1,
        slide: 0.99999,
    };
    let mesh = all(cut.apply(&mesh).unwrap());
    let clean = DissolveDegenerate { distance: 0.001 }.apply(&mesh).unwrap();
    assert_ball(&clean);
    assert_eq!(counts(&clean), counts(&ball(8)));
}

#[test]
fn vertices_merge_where_the_user_clicked() {
    let mut mesh = select(cube(), Domain::Vertex, |vertex| vertex < 4);
    let nothing = Merge {
        place: MergeAt::First,
    };
    assert!(nothing.apply(&mesh).is_err());
    pick(&mut mesh, Domain::Vertex, &[2, 1]);
    for (place, vertex) in [(MergeAt::First, 2), (MergeAt::Last, 1)] {
        let merged = Merge { place }.apply(&mesh).unwrap();
        assert_eq!(merged.count(Domain::Vertex), 5);
        assert!(merged.positions().contains(&mesh.position(vertex)));
        assert!(!merged.positions().contains(&mesh.position(0)));
    }
}

#[test]
fn moved_vertices_merge_with_those_that_they_reach() {
    let mesh = select(grid(2), Domain::Vertex, |vertex| vertex == 4);
    let mut step = Move {
        offset: Vec3::new(1.0, 0.0, 0.0005),
        ..Move::default()
    };
    assert_eq!(counts(&step.apply(&mesh).unwrap()), counts(&mesh));
    step.merge_closer_than = 0.001;
    let merged = step.apply(&mesh).unwrap();
    assert_eq!(merged.count(Domain::Vertex), 8);
    assert!(merged.positions().contains(&mesh.position(5)));
    let selection = Selection::of(&merged);
    let selected: Vec<_> = selection.elements(Domain::Vertex).collect();
    assert_eq!(selected.len(), 1);
    assert_eq!(merged.position(selected[0]), mesh.position(5));
}

#[test]
fn edges_leave_without_their_vertices() {
    let mesh = select(grid(2), Domain::Vertex, |vertex| [4, 5].contains(&vertex));
    let what = Removed::EdgesAndFaces;
    let left = Delete { what }.apply(&mesh).unwrap();
    assert_eq!(counts(&left), [9, 11, 2]);
}
