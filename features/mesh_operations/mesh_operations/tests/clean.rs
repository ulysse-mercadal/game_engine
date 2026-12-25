//! Operations that repair a mesh, or make it lighter.

use edit_mesh_types::{Domain, EditMesh, names, newell_normal};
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

/// A shape with two flat ends of many sides, and squares around it.
///
/// # Arguments
///
/// * `sides` - How many sides the ends have.
fn prism(sides: u32) -> EditMesh {
    let turn = std::f32::consts::TAU / sides as f32;
    let points = (0..2 * sides).map(|index| {
        let (z, x) = ((index % sides) as f32 * turn).sin_cos();
        Vec3::new(x, (index / sides) as f32, z)
    });
    let mut faces: Vec<Vec<u32>> = vec![(0..sides).collect(), (sides..2 * sides).rev().collect()];
    faces.extend((0..sides).map(|side| {
        let next = (side + 1) % sides;
        vec![side, side + sides, next + sides, next]
    }));
    EditMesh::new(points.collect(), &faces, &[]).unwrap()
}

/// How many edges are seams.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn seams(mesh: &EditMesh) -> usize {
    let seams = mesh.values::<bool>(Domain::Edge, names::SEAM);
    seams.unwrap_or_default().iter().filter(|it| **it).count()
}

/// The mesh with a seam on the edge between two vertices.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `ends` - The vertices, the lowest one first.
fn with_seam(mut mesh: EditMesh, ends: [u32; 2]) -> EditMesh {
    let edge = mesh.edges().iter().position(|it| *it == ends).unwrap();
    mesh.values_mut::<bool>(Domain::Edge, names::SEAM)[edge] = true;
    mesh
}

#[test]
fn a_face_whose_corners_merge_is_cut_there() {
    let prism = prism(5);
    assert_closed(&prism);
    let mut mesh = select(prism.clone(), Domain::Vertex, |vertex| vertex == 0);
    let step = Move {
        offset: mesh.position(2) - mesh.position(0),
        merge_closer_than: 0.001,
        ..Move::default()
    };
    let moved = step.apply(&mesh).unwrap();
    assert_closed(&moved);
    assert_eq!(moved.count(Domain::Vertex), 9);
    mesh = select(prism, Domain::Vertex, |vertex| [0, 2].contains(&vertex));
    pick(&mut mesh, Domain::Vertex, &[0, 2]);
    let place = MergeAt::Last;
    assert_closed(&Merge { place }.apply(&mesh).unwrap());
}

#[test]
fn holes_that_touch_are_all_filled() {
    let mesh = select(grid(4), Domain::Face, |face| [5, 10].contains(&face));
    let what = Removed::Faces;
    let open = all(Delete { what }.apply(&mesh).unwrap());
    let filled = FillHoles::default().apply(&open).unwrap();
    assert_eq!(counts(&filled), counts(&grid(4)));
}

#[test]
fn a_hole_is_filled_next_to_a_face_that_is_turned_over() {
    let mesh = select(cube(), Domain::Face, |face| face == 0);
    let what = Removed::Faces;
    let open = Delete { what }.apply(&mesh).unwrap();
    let turned = select(open, Domain::Face, |face| face == 1);
    let turned = all(Flip.apply(&turned).unwrap());
    let filled = FillHoles::default().apply(&turned).unwrap();
    assert_eq!(filled.count(Domain::Face), 6);
    assert_eq!(filled.count(Domain::Edge), 12);
}

#[test]
fn a_face_alone_is_not_covered_by_another() {
    let points = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    let mesh = all(mesh(&points, &[&[0, 1, 2]], &[]));
    assert!(FillHoles::default().apply(&mesh).is_err());
}

#[test]
fn seams_stay_on_the_edges_that_replace_theirs() {
    let points = [
        [0.0, 0.0, 0.0],
        [2.0, 0.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, -1.0, 0.0],
        [1.0, 0.0, 0.0],
    ];
    let faces: [&[u32]; 4] = [&[0, 4, 2], &[4, 1, 2], &[0, 1, 4], &[1, 0, 3]];
    let thin = with_seam(all(mesh(&points, &faces, &[])), [0, 1]);
    let clean = DissolveDegenerate::default().apply(&thin).unwrap();
    assert_eq!(seams(&clean), 2);
    let grid = Triangulate.apply(&all(grid(2))).unwrap();
    let both = grid.edges().iter().filter(|ends| {
        let others = [[4, 1], [1, 4], [5, 1], [1, 5]];
        others.contains(ends)
    });
    for ends in both.copied().collect::<Vec<_>>() {
        let mesh = with_seam(grid.clone(), ends);
        let mesh = select(mesh, Domain::Vertex, |vertex| vertex == 4);
        let step = Move {
            offset: Vec3::X,
            merge_closer_than: 0.001,
            ..Move::default()
        };
        assert_eq!(seams(&step.apply(&mesh).unwrap()), 1, "{ends:?}");
    }
}

#[test]
fn a_line_is_not_straightened_where_a_seam_stops() {
    let half = Subdivide { cuts: 1 }.apply(&all(cube())).unwrap();
    let middle = half.edges().iter().find(|ends| ends[0] == 0).copied();
    let mesh = with_seam(all(half.clone()), middle.unwrap());
    let flat = DissolveFlat::default().apply(&mesh).unwrap();
    assert_eq!(counts(&flat), [9, 13, 6]);
    assert_eq!(seams(&flat), 1);
    let flat = DissolveFlat::default().apply(&all(half)).unwrap();
    assert_eq!(counts(&flat), counts(&cube()));
}

#[test]
fn corners_on_a_straight_side_are_not_hollow_far_away() {
    let points = [
        [0.0, 0.0, 0.0],
        [0.25, 0.0, 0.0],
        [0.5, 0.0, 0.0],
        [0.5, 0.25, 0.0],
        [0.5, 0.5, 0.0],
        [0.25, 0.5, 0.0],
        [0.0, 0.5, 0.0],
        [0.0, 0.25, 0.0],
    ];
    let square = all(mesh(&points, &[&[0, 1, 2, 3, 4, 5, 6, 7]], &[]));
    for turn in 0..200 {
        let turn = turn as f32 * 0.37;
        let turned = glam::Quat::from_euler(glam::EulerRot::XYZ, turn, turn * 1.7, turn * 0.3);
        let mut far = square.clone();
        for point in far.positions_mut() {
            *point = turned * *point + Vec3::splat(100.0);
        }
        assert!(SplitConcave.apply(&far).is_err(), "{turn}");
    }
}

/// Faces that are not selected keep their vertices, even with selected ones all around.
#[test]
fn a_face_that_is_not_selected_is_not_decimated() {
    let ball = ball(8);
    let mesh = select(ball.clone(), Domain::Face, |face| face != 40);
    let lighter = DecimateSelected { ratio: 0.2 }.apply(&mesh).unwrap();
    assert_ball(&lighter);
    assert!(lighter.count(Domain::Face) < ball.count(Domain::Face) / 2);
    for vertex in ball.face(40).vertices() {
        assert!(lighter.positions().contains(&ball.position(vertex)));
    }
}

#[test]
fn odd_settings_do_not_break_the_mesh() {
    let mesh = select(grid(3), Domain::Face, |face| face == 0);
    for factor in [f32::NAN, f32::INFINITY, -1.0] {
        let flat = MakePlanar { factor, repeat: 2 }.apply(&mesh).unwrap();
        assert_eq!(flat.positions(), mesh.positions());
    }
    let angle = f32::NAN;
    assert!(SplitNonPlanar { angle }.apply(&all(cube())).is_err());
}

/// Two faces without area on the same three vertices, which nothing else uses.
#[test]
fn a_flat_pocket_leaves() {
    let points = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    let mesh = all(mesh(&points, &[&[0, 1, 2], &[1, 0, 2]], &[]));
    let clean = DissolveDegenerate::default().apply(&mesh).unwrap();
    assert_eq!(clean.count(Domain::Face), 0);
}

#[test]
fn long_lines_are_straightened_at_once() {
    let count = 40_000_u32;
    let points = (0..2 * (count + 1)).map(|index| {
        let (row, column) = (index % 2, index / 2);
        Vec3::new(column as f32, 0.0, row as f32)
    });
    let faces = (0..count).map(|it| [0, 1, 3, 2].map(|corner| it * 2 + corner).to_vec());
    let faces: Vec<_> = faces.collect();
    let strip = all(EditMesh::new(points.collect(), &faces, &[]).unwrap());
    let start = std::time::Instant::now();
    let flat = DissolveFlat::default().apply(&strip).unwrap();
    assert_eq!(counts(&flat), [4, 4, 1]);
    assert!(start.elapsed().as_secs() < 10);
}
