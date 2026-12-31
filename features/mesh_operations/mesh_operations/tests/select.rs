//! Operations that only change what is selected.

use edit_mesh_types::{Domain, EditMesh, Topology, Weight, Weights, names};
use glam::Vec3;
use mesh_operations::*;
use mesh_testing::{ball, cube, edge, grid};
use mesh_tools_types::{Selection, active, hide_faces, pick};
use modeling_types::Operation;

/// The mesh with these elements picked one after the other, and nothing else.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of the elements.
/// * `elements` - The elements, in order.
fn picked(mut mesh: EditMesh, domain: Domain, elements: &[u32]) -> EditMesh {
    Selection::of_elements(&mesh, domain, |it| elements.contains(&it)).write(&mut mesh);
    pick(&mut mesh, domain, elements);
    mesh
}

/// The numbers of the elements that an operation leaves selected.
///
/// # Arguments
///
/// * `operation` - The operation.
/// * `mesh` - The mesh.
/// * `domain` - The kind of the elements.
fn found(operation: &impl Operation, mesh: &EditMesh, domain: Domain) -> Vec<u32> {
    let mesh = operation.apply(mesh).unwrap();
    Selection::of(&mesh).elements(domain).collect()
}

/// A grid of three squares by three has sixteen vertices, four in each row.
#[test]
fn the_shortest_path_goes_from_one_element_to_another() {
    let mesh = picked(grid(3), Domain::Vertex, &[0]);
    let path = SelectPath {
        to: Some(3),
        ..SelectPath::default()
    };
    assert_eq!(found(&path, &mesh, Domain::Vertex), [0, 1, 2, 3]);
    let after = path.apply(&mesh).unwrap();
    assert_eq!(active(&after, Domain::Vertex), Some(3));
    let across = SelectPath {
        to: Some(15),
        diagonals: true,
        ..SelectPath::default()
    };
    assert_eq!(found(&across, &mesh, Domain::Vertex), [0, 5, 10, 15]);
    let all = SelectPath {
        to: Some(10),
        fills: true,
        ..SelectPath::default()
    };
    let region = [0, 1, 2, 4, 5, 6, 8, 9, 10];
    assert_eq!(found(&all, &mesh, Domain::Vertex), region);
    let some = SelectPath { skipped: 1, ..path };
    assert_eq!(found(&some, &mesh, Domain::Vertex), [0, 2, 3]);
    assert!(SelectPath::default().apply(&mesh).is_err());
    let both = picked(grid(3), Domain::Face, &[0, 2]);
    let faces = SelectPath {
        what: Elements::Faces,
        ..SelectPath::default()
    };
    assert_eq!(found(&faces, &both, Domain::Face), [0, 1, 2]);
}

#[test]
fn a_path_stops_where_nothing_goes_on() {
    let far = cube().joined(&cube(), glam::Affine3A::from_translation(Vec3::X * 5.0));
    let mesh = picked(far, Domain::Vertex, &[0, 9]);
    for fills in [false, true] {
        let path = SelectPath {
            fills,
            ..SelectPath::default()
        };
        assert!(path.apply(&mesh).is_err());
    }
}

#[test]
fn the_next_element_follows_the_last_two() {
    let next = |what| SelectNext { what };
    let line = picked(grid(6), Domain::Vertex, &[7, 8]);
    let line = next(Elements::Vertices).apply(&line).unwrap();
    assert_eq!(active(&line, Domain::Vertex), Some(9));
    let back = SelectPrevious::default().apply(&line).unwrap();
    assert_eq!(active(&back, Domain::Vertex), Some(8));
    let faces = picked(grid(6), Domain::Face, &[0, 2]);
    let faces = next(Elements::Faces).apply(&faces).unwrap();
    assert_eq!(active(&faces, Domain::Face), Some(4), "the gap is the same");
    let mesh = grid(6);
    let side = |start: u32| edge(&mesh, start, start + 7);
    let ring = picked(mesh.clone(), Domain::Edge, &[side(8), side(9)]);
    let ring = next(Elements::Edges).apply(&ring).unwrap();
    assert_eq!(active(&ring, Domain::Edge), Some(side(10)));
    let end = picked(grid(2), Domain::Face, &[0, 1]);
    assert!(next(Elements::Faces).apply(&end).is_err());
    let alone = picked(grid(2), Domain::Face, &[0]);
    assert!(next(Elements::Faces).apply(&alone).is_err());
}

#[test]
fn one_element_out_of_several_stays() {
    let mesh = SelectAll::default().apply(&grid(3)).unwrap();
    let faces = |skipped, offset| Alternate {
        what: Elements::Faces,
        skipped,
        offset,
        ..Alternate::default()
    };
    assert_eq!(found(&faces(1, 0), &mesh, Domain::Face), [0, 2, 4, 6, 8]);
    assert_eq!(found(&faces(1, 1), &mesh, Domain::Face), [1, 3, 5, 7]);
    assert_eq!(found(&faces(3, 0), &mesh, Domain::Face), [0, 8]);
}

#[test]
fn a_part_of_the_elements_is_taken_at_random() {
    let random = SelectRandom {
        what: Elements::Faces,
        amount: 0.25,
        ..SelectRandom::default()
    };
    let mesh = grid(8);
    let first = found(&random, &mesh, Domain::Face);
    assert_eq!(first.len(), 16);
    assert_eq!(found(&random, &mesh, Domain::Face), first);
    let other = SelectRandom {
        seed: 1,
        ..random.clone()
    };
    assert_ne!(found(&other, &mesh, Domain::Face), first);
    let less = SelectRandom {
        removes: true,
        ..random
    };
    let all = SelectAll::default().apply(&mesh).unwrap();
    assert_eq!(found(&less, &all, Domain::Face).len(), 48);
}

#[test]
fn the_other_side_of_a_mirror_is_selected() {
    let mesh = cube();
    let right = (0..8).filter(|it| mesh.position(*it).x > 0.0);
    let right: Vec<_> = right.collect();
    let mesh = picked(mesh, Domain::Vertex, &right);
    let left = found(&SelectMirrored::default(), &mesh, Domain::Vertex);
    assert_eq!(left.len(), 4);
    assert!(left.iter().all(|it| mesh.position(*it).x < 0.0));
    let both = SelectMirrored {
        adds: true,
        ..SelectMirrored::default()
    };
    assert_eq!(found(&both, &mesh, Domain::Vertex).len(), 8);
}

#[test]
fn flat_faces_and_sharp_edges_are_found() {
    let one = picked(grid(3), Domain::Face, &[4]);
    assert_eq!(found(&SelectFlat::default(), &one, Domain::Face).len(), 9);
    let one = picked(cube(), Domain::Face, &[0]);
    assert_eq!(found(&SelectFlat::default(), &one, Domain::Face), [0]);
    let sharp = SelectSharp::default();
    assert_eq!(found(&sharp, &cube(), Domain::Edge).len(), 12);
    assert!(found(&sharp, &grid(3), Domain::Edge).is_empty());
}

/// The middle face of a grid, and the lines around it.
#[test]
fn lines_go_around_faces_and_holes() {
    let mesh = picked(grid(3), Domain::Face, &[4]);
    let around = SelectBorder.apply(&mesh).unwrap();
    assert_eq!(
        Selection::of(&around)
            .edges
            .iter()
            .filter(|it| **it)
            .count(),
        4
    );
    let inside = found(&SelectInside::default(), &around, Domain::Face);
    assert_eq!(inside, [4]);
    let larger = SelectInside { larger: true };
    assert_eq!(found(&larger, &around, Domain::Face).len(), 8);
    let open = picked(grid(3), Domain::Vertex, &[5, 6]);
    assert!(SelectInside::default().apply(&open).is_err());
    let holes = SelectHoles::default();
    assert!(holes.apply(&open).is_err());
    let corner = picked(grid(3), Domain::Vertex, &[0]);
    assert_eq!(found(&holes, &corner, Domain::Edge).len(), 12);
}

/// A side of the sheet is a border, but no line closes with it alone.
#[test]
fn a_line_that_does_not_close_has_no_inside() {
    let mesh = grid(3);
    let run = [[0, 1], [1, 2], [2, 3], [3, 7]].map(|[a, b]| edge(&mesh, a, b));
    for count in [1, 3, 4] {
        let open = picked(mesh.clone(), Domain::Edge, &run[..count]);
        let inside = SelectInside::default().apply(&open);
        assert!(inside.is_err(), "{count} edges");
    }
    let across = [[1, 5], [5, 9], [9, 13]].map(|[a, b]| edge(&mesh, a, b));
    let cut = picked(mesh, Domain::Edge, &across);
    let inside = found(&SelectInside::default(), &cut, Domain::Face);
    assert_eq!(inside, [0, 3, 6]);
}

#[test]
fn a_line_along_the_border_has_two_sides() {
    let [smaller, larger] = [false, true].map(|larger| SelectInside { larger });
    let corner = picked(grid(3), Domain::Face, &[0]);
    let around = SelectBorder.apply(&corner).unwrap();
    assert_eq!(found(&smaller, &around, Domain::Face), [0]);
    assert_eq!(found(&larger, &around, Domain::Face).len(), 8);
    for half in [0, 2] {
        let half = [half, half + 1];
        let around = picked(grid(2), Domain::Face, &half);
        let around = SelectBorder.apply(&around).unwrap();
        assert_eq!(found(&smaller, &around, Domain::Face), half);
    }
}

/// The column in the middle of the sheet is hidden, but not the lines on its sides.
#[test]
fn a_selection_does_not_go_through_what_is_hidden() {
    let mut mesh = grid(3);
    let topology = Topology::new(&mesh);
    let hidden: Vec<_> = (0..9).map(|face| face % 3 == 1).collect();
    hide_faces(&mut mesh, &topology, &hidden);
    let mut mesh = picked(mesh, Domain::Vertex, &[0]);
    let left = [0, 1, 4, 5, 8, 9, 12, 13];
    let linked = found(&SelectLinked::default(), &mesh, Domain::Vertex);
    assert_eq!(linked, left);
    for _ in 0..5 {
        mesh = Grow.apply(&mesh).unwrap();
    }
    let grown: Vec<_> = Selection::of(&mesh).elements(Domain::Vertex).collect();
    assert_eq!(grown, left);
}

#[test]
fn every_selected_edge_has_its_loop() {
    let mesh = grid(4);
    let starts = [edge(&mesh, 6, 7), edge(&mesh, 6, 11)];
    let mesh = picked(mesh, Domain::Edge, &starts);
    let lines = SelectLoop::default();
    assert_eq!(found(&lines, &mesh, Domain::Edge).len(), 8);
    let none = grid(4);
    assert!(lines.apply(&none).is_err());
}

#[test]
fn a_side_starts_from_the_last_element() {
    let mesh = picked(grid(4), Domain::Vertex, &[0, 12]);
    let place = mesh.position(12).x;
    let above = found(&SelectSide::default(), &mesh, Domain::Vertex);
    let after = above.iter().filter(|it| **it != 0);
    assert!(after.clone().all(|it| mesh.position(*it).x >= place - 1e-3));
    let level = SelectSide {
        side: Side::Level,
        ..SelectSide::default()
    };
    assert_eq!(found(&level, &mesh, Domain::Vertex).len(), 6);
    let all = SelectAll::default().apply(&grid(4)).unwrap();
    assert!(level.apply(&all).is_err());
}

#[test]
fn marks_and_numbers_are_attributes() {
    let mut mesh = cube();
    let by = |name: &str| SelectByAttribute {
        name: name.to_owned(),
        ..SelectByAttribute::default()
    };
    assert!(by("").apply(&mesh).is_err());
    mesh.values_mut::<bool>(Domain::Edge, names::SEAM)[3] = true;
    mesh.values_mut::<f32>(Domain::Edge, names::CREASE)[5] = 1.0;
    assert_eq!(found(&by(""), &mesh, Domain::Edge), [3]);
    assert_eq!(found(&by("crease"), &mesh, Domain::Edge), [5]);
    assert!(by("nothing").apply(&mesh).is_err());
    assert!(by(names::SELECTED).apply(&mesh).is_err());
}

/// Two cubes that share a face have an inside, and a square with a line has loose ends.
#[test]
fn bad_geometry_is_found() {
    let clean = SelectNonManifold::default();
    assert!(found(&clean, &cube(), Domain::Vertex).is_empty());
    let hole = found(&clean, &grid(3), Domain::Vertex);
    assert_eq!(hole.len(), 12);
    let corners = [Vec3::ZERO, Vec3::X, Vec3::new(1.0, 0.0, 1.0), Vec3::Z];
    let away = [Vec3::Y, Vec3::Y * 2.0, Vec3::Y * 3.0];
    let places = corners.into_iter().chain(away).collect();
    let mesh = EditMesh::new(places, &[vec![0, 3, 2, 1]], &[[4, 5]]).unwrap();
    let loose = |what| SelectLoose { what, adds: false };
    assert_eq!(
        found(&loose(Elements::Vertices), &mesh, Domain::Vertex),
        [6]
    );
    assert_eq!(found(&loose(Elements::Edges), &mesh, Domain::Edge), [4]);
    assert_eq!(found(&loose(Elements::Faces), &mesh, Domain::Face), [0]);
    let touching = SelectNonManifold {
        borders: false,
        wires: false,
        ..clean
    };
    assert_eq!(found(&touching, &mesh, Domain::Vertex), [6]);
    let bow = [vec![0, 3, 2, 1], vec![0, 4, 5, 6]];
    let places = corners.into_iter().chain(away.map(|it| -it)).collect();
    let bow = EditMesh::new(places, &bow, &[]).unwrap();
    assert_eq!(found(&touching, &bow, Domain::Vertex), [0]);
}

#[test]
fn a_wall_inside_of_a_shape_is_found() {
    let place = |x: u32, y: u32, z: u32| Vec3::new(x as f32, y as f32, z as f32);
    let places = (0..12)
        .map(|it| place(it / 4, it / 2 % 2, it % 2))
        .collect();
    let around = |start: u32| {
        [[0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]]
            .map(|face| face.map(|it| it + start).to_vec())
    };
    let mut faces = [around(0), around(4)].concat();
    faces.extend([0, 4, 8].map(|start| [0, 2, 3, 1].map(|it| it + start).to_vec()));
    let mesh = EditMesh::new(places, &faces, &[]).unwrap();
    let inside = SelectInterior::default();
    assert_eq!(found(&inside, &mesh, Domain::Face), [9]);
}

#[test]
fn elements_are_found_by_what_they_have_around() {
    let mesh = ball(6);
    let sides = SelectBySides {
        sides: 3,
        ..SelectBySides::default()
    };
    let triangles = found(&sides, &mesh, Domain::Face);
    let is_triangle = |face: &u32| mesh.face(*face).len() == 3;
    assert!(!triangles.is_empty() && triangles.iter().all(is_triangle));
    let poles = SelectByEdges::default();
    assert_eq!(found(&poles, &mesh, Domain::Vertex).len(), 2);
    assert!(found(&poles, &grid(3), Domain::Vertex).is_empty());
    let borders = SelectByEdges {
        only_inside: false,
        ..poles
    };
    assert_eq!(found(&borders, &grid(3), Domain::Vertex).len(), 12);
}

#[test]
fn vertices_without_a_group_are_found() {
    let mut mesh = cube();
    assert!(SelectUngrouped::default().apply(&mesh).is_err());
    let weight = |group| Weight { group, value: 1.0 };
    let mut weights = vec![Vec::new(); 8];
    weights[2].push(weight(0));
    weights[3].extend([weight(0), weight(1)]);
    weights[4].push(weight(1));
    let groups = vec!["Arm".to_owned(), "Leg".to_owned()];
    mesh.set_weights(Weights::new(groups, weights).unwrap())
        .unwrap();
    let alone = SelectUngrouped::default();
    assert_eq!(found(&alone, &mesh, Domain::Vertex), [0, 1, 5, 6, 7]);
    let mesh = picked(mesh, Domain::Vertex, &[2]);
    let same = SelectSimilarVertices {
        by: VertexTrait::Groups,
        ..SelectSimilarVertices::default()
    };
    assert_eq!(found(&same, &mesh, Domain::Vertex), [2, 3]);
}

#[test]
fn elements_are_compared_with_the_selected_ones() {
    let stretched = Resize {
        factors: glam::Mat3::from_diagonal(Vec3::new(2.0, 1.0, 1.0)),
        ..Resize::default()
    };
    let mesh = SelectAll::default().apply(&cube()).unwrap();
    let mesh = stretched.apply(&mesh).unwrap();
    let length = |edge: u32| {
        let [a, b] = mesh.edges()[edge as usize].map(|end| mesh.position(end));
        a.distance(b)
    };
    let short = (0..12).find(|it| length(*it) < 3.0).unwrap();
    let one = picked(mesh.clone(), Domain::Edge, &[short]);
    let edges = |by, compare| SelectSimilarEdges {
        by,
        compare,
        ..SelectSimilarEdges::default()
    };
    let count = |by, compare| found(&edges(by, compare), &one, Domain::Edge).len();
    assert_eq!(count(EdgeTrait::Length, Compare::Equal), 8);
    assert_eq!(count(EdgeTrait::Length, Compare::More), 5);
    assert_eq!(count(EdgeTrait::Length, Compare::Different), 5);
    assert_eq!(count(EdgeTrait::Length, Compare::Less), 1);
    assert_eq!(count(EdgeTrait::Direction, Compare::Equal), 4);
    assert_eq!(count(EdgeTrait::Angle, Compare::Equal), 12);
    let more = edges(EdgeTrait::Direction, Compare::More);
    assert!(more.apply(&one).is_err(), "directions have no order");
    let one = picked(mesh, Domain::Face, &[0]);
    let faces = |by| SelectSimilarFaces {
        by,
        ..SelectSimilarFaces::default()
    };
    let count = |by| found(&faces(by), &one, Domain::Face).len();
    assert_eq!(count(FaceTrait::Direction), 1);
    assert_eq!(count(FaceTrait::Plane), 1);
    assert_eq!(count(FaceTrait::Material), 6);
    assert!([2, 4].contains(&count(FaceTrait::Area)));
    assert_eq!(count(FaceTrait::Area), count(FaceTrait::Perimeter));
    let flat = picked(grid(3), Domain::Face, &[0]);
    assert_eq!(
        found(&faces(FaceTrait::Plane), &flat, Domain::Face).len(),
        9
    );
    let vertices = picked(grid(3), Domain::Vertex, &[0]);
    let corners = SelectSimilarVertices {
        by: VertexTrait::Edges,
        ..SelectSimilarVertices::default()
    };
    assert_eq!(found(&corners, &vertices, Domain::Vertex).len(), 4);
}

/// A triangle at a pole of a ball and the square below it are the same everywhere around both poles.
#[test]
fn regions_are_found_whatever_their_place() {
    let mesh = ball(6);
    let sides = |face: u32| mesh.face(face).len();
    let faces = || 0..mesh.count(Domain::Face) as u32;
    let triangle = faces().find(|face| sides(*face) == 3).unwrap();
    let edges: Vec<_> = mesh.face(triangle).edges().collect();
    let is_beside = |face: &u32| mesh.face(*face).edges().any(|edge| edges.contains(&edge));
    let square = faces().find(|face| sides(*face) == 4 && is_beside(face));
    let region = picked(mesh.clone(), Domain::Face, &[triangle, square.unwrap()]);
    let found = found(&SelectSimilarRegions, &region, Domain::Face);
    let triangles = faces().filter(|face| sides(*face) == 3).count();
    assert_eq!(found.len(), 2 * triangles);
    assert_eq!(
        found.iter().filter(|face| sides(**face) == 3).count(),
        triangles
    );
}

/// Every other face of a grid, then a large block of it: neither takes long.
#[test]
fn many_or_large_regions_are_compared_quickly() {
    let sparse: Vec<_> = (0..100 * 100)
        .filter(|face| face % 200 < 100 && face % 2 == 0)
        .collect();
    let mesh = grid(100);
    let some = SelectBySides::default().apply(&mesh).unwrap();
    assert_eq!(Selection::of(&some).elements(Domain::Face).count(), 10_000);
    let mesh = picked(mesh, Domain::Face, &sparse);
    assert_eq!(
        found(&SelectSimilarRegions, &mesh, Domain::Face).len(),
        10_000
    );
    let all = SelectAll::default().apply(&mesh).unwrap();
    assert_eq!(
        found(&SelectInside::default(), &all, Domain::Face).len(),
        10_000
    );
}

#[test]
fn what_was_selected_stays_with_what_is_added() {
    let mesh = picked(grid(3), Domain::Vertex, &[5]);
    let faces = SelectBySides {
        sides: 3,
        ..SelectBySides::default()
    };
    assert_eq!(found(&faces, &mesh, Domain::Vertex), [5]);
    assert_eq!(found(&SelectSharp::default(), &mesh, Domain::Vertex), [5]);
}

#[test]
fn a_path_follows_the_order_of_the_picks() {
    let mesh = picked(grid(6), Domain::Vertex, &[5, 0]);
    let path = SelectPath {
        skipped: 2,
        ..SelectPath::default()
    };
    let after = path.apply(&mesh).unwrap();
    assert_eq!(active(&after, Domain::Vertex), Some(0));
    assert_eq!(found(&path, &mesh, Domain::Vertex), [0, 2, 5]);
}

#[test]
fn a_mirror_is_exact_far_from_the_origin() {
    let far = grid(20).joined(&EditMesh::default(), glam::Affine3A::IDENTITY);
    let mut far = SelectAll::default().apply(&far).unwrap();
    let start = far.positions().iter().copied().sum::<Vec3>() / far.positions().len() as f32;
    for place in far.positions_mut() {
        *place = (*place - start) * 0.05 + Vec3::Z * 1000.0;
    }
    let one = picked(far, Domain::Vertex, &[0]);
    assert_eq!(
        found(&SelectMirrored::default(), &one, Domain::Vertex).len(),
        1
    );
}

#[test]
fn a_picked_face_that_is_cut_is_not_picked_anymore() {
    let mesh = picked(cube(), Domain::Face, &[2]);
    let cut = Subdivide::default().apply(&mesh).unwrap();
    assert_eq!(active(&cut, Domain::Face), None);
}
