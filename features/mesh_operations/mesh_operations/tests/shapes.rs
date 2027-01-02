//! Operations that add vertices, edges or faces, or remove them.

use edit_mesh_types::{Domain, EditMesh, Topology, names, newell_normal};
use glam::{Mat3, Vec2, Vec3, Vec3Swizzles};
use mesh_operations::*;
use mesh_testing::{assert_ball, assert_closed, counts, cube, grid, volume};
use mesh_tools_types::Selection;
use modeling_types::{Gesture, Limit, Operation};
use std::f32::consts::{FRAC_1_SQRT_2, PI, SQRT_2, TAU};

/// The mesh with only these vertices selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `vertices` - The vertices.
fn select_vertices(mut mesh: EditMesh, vertices: &[u32]) -> EditMesh {
    let selection = Selection::of_vertices(&mesh, |vertex| vertices.contains(&vertex));
    selection.write(&mut mesh);
    mesh
}

/// The mesh with only these edges selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `edges` - The edges.
fn select_edges(mut mesh: EditMesh, edges: &[u32]) -> EditMesh {
    let selection = Selection::of_edges(&mesh, |edge| edges.contains(&edge));
    selection.write(&mut mesh);
    mesh
}

/// The mesh with only these faces selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `faces` - The faces.
fn select_faces(mut mesh: EditMesh, faces: &[u32]) -> EditMesh {
    let selection = Selection::of_faces(&mesh, |face| faces.contains(&face));
    selection.write(&mut mesh);
    mesh
}

/// The mesh with everything selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn select_all(mesh: EditMesh) -> EditMesh {
    SelectAll::default().apply(&mesh).unwrap()
}

/// The edge between two places.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `a` - Where one end is.
/// * `b` - Where the other end is.
fn edge_between(mesh: &EditMesh, a: Vec3, b: Vec3) -> u32 {
    let edges = mesh.edges().iter();
    let mut ends = edges.map(|ends| ends.map(|end| mesh.position(end)));
    let edge = ends.position(|ends| ends == [a, b] || ends == [b, a]);
    edge.unwrap() as u32
}

/// The first face that looks in a direction.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `normal` - The direction, of length 1.
fn face_towards(mesh: &EditMesh, normal: Vec3) -> u32 {
    let mut faces = 0..mesh.count(Domain::Face) as u32;
    let is_wanted = |face: &u32| mesh.face_normal(*face).dot(normal) > 0.99;
    faces.find(is_wanted).unwrap()
}

/// How many vertices, edges and faces are selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn selected(mesh: &EditMesh) -> [usize; 3] {
    let selection = Selection::of(mesh);
    [Domain::Vertex, Domain::Edge, Domain::Face].map(|domain| selection.elements(domain).count())
}

/// Checks that two numbers are almost the same.
///
/// # Arguments
///
/// * `a` - The number to check.
/// * `b` - The number that it should be.
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-3 * b.abs().max(1.0), "{a} is not {b}");
}

/// The farthest vertex of the selection from an axis that goes up through the middle.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn reach(mesh: &EditMesh) -> f32 {
    let selection = Selection::of(mesh);
    let places = selection.elements(Domain::Vertex);
    let places = places.map(|vertex| mesh.position(vertex).xz().abs().max_element());
    places.fold(0.0, f32::max)
}

/// The top of a cube of 2 meters is a square, whose sides are cut in different ways.
#[test]
fn a_band_goes_around_the_selection() {
    let top = face_towards(&cube(), Vec3::Y);
    let mesh = select_faces(cube(), &[top]);
    let out = Inset {
        thickness: 0.5,
        goes_out: true,
        ..Inset::default()
    };
    let banded = out.apply(&mesh).unwrap();
    assert_ball(&banded);
    assert_eq!(counts(&banded), [12, 20, 10]);
    assert_eq!(selected(&banded), [4, 4, 1]);
    close(volume(&banded), 8.0);
    let low = banded.positions().iter().filter(|it| it.y == 0.5).count();
    assert_eq!(low, 4);
    let lifted = Inset { depth: 1.0, ..out };
    let highest = lifted.apply(&mesh).unwrap();
    let highest = highest.positions().iter().map(|it| it.y);
    close(highest.fold(f32::MIN, f32::max), 2.0);
}

/// Two faces at a corner of a sheet: the band is only where the other faces are.
#[test]
fn a_band_can_leave_the_border_of_a_sheet() {
    let mesh = select_faces(grid(2), &[0]);
    let inset = Inset {
        thickness: 0.25,
        follows_borders: false,
        ..Inset::default()
    };
    let banded = inset.apply(&mesh).unwrap();
    assert_eq!(counts(&banded), [9 + 3, 12 + 5, 4 + 2]);
    let size = |mesh: &EditMesh| {
        let selection = Selection::of(mesh);
        let places = selection.elements(Domain::Vertex);
        let places: Vec<_> = places.map(|it| mesh.position(it)).collect();
        let high = places.iter().copied().reduce(Vec3::max).unwrap();
        high - places.into_iter().reduce(Vec3::min).unwrap()
    };
    let before = size(&mesh);
    let after = size(&banded);
    assert!((before - after - Vec3::new(0.25, 0.0, 0.25)).length() < 1e-5);
    assert!(inset.apply(&select_all(grid(2))).is_ok());
}

/// Without it, a corner goes as far as the sides instead of far enough for the width.
#[test]
fn a_band_that_is_not_even_is_thinner_at_corners() {
    let top = face_towards(&cube(), Vec3::Y);
    let mesh = select_faces(cube(), &[top]);
    for each_face in [false, true] {
        let inset = |is_even| {
            let inset = Inset {
                thickness: 0.5,
                each_face,
                is_even,
                ..Inset::default()
            };
            reach(&inset.apply(&mesh).unwrap())
        };
        close(inset(true), 0.5);
        close(inset(false), 1.0 - 0.5 * FRAC_1_SQRT_2);
    }
}

/// An edge between two faces with a right angle.
#[test]
fn the_width_of_a_bevel_is_measured_in_several_ways() {
    let mesh = cube();
    let ridge = edge_between(&mesh, Vec3::ONE, Vec3::new(1.0, 1.0, -1.0));
    let mesh = select_edges(mesh, &[ridge]);
    let ways = [
        (BevelWidth::Offset, 0.2),
        (BevelWidth::Width, 0.2 * FRAC_1_SQRT_2),
        (BevelWidth::Depth, 0.2 * SQRT_2),
    ];
    for (measured, expected) in ways {
        let bevel = BevelEdges {
            width: 0.2,
            measured,
            ..BevelEdges::default()
        };
        let cut = bevel.apply(&mesh).unwrap();
        close(volume(&cut), 8.0 - expected * expected);
    }
}

#[test]
fn vertices_are_smoothed_along_some_axes() {
    let mesh = select_all(cube());
    let smooth = SmoothVertices {
        y: false,
        ..SmoothVertices::default()
    };
    let flat = smooth.apply(&mesh).unwrap();
    let places = flat.positions().iter().zip(mesh.positions());
    assert!(places.clone().all(|(new, old)| new.y == old.y));
    assert!(places.into_iter().all(|(new, old)| new.x != old.x));
}

/// What extrudes the selection this far.
///
/// # Arguments
///
/// * `offset` - How far it goes, in meters.
fn pull(offset: Vec3) -> Extrude {
    Extrude {
        offset,
        ..Extrude::default()
    }
}

/// The top of the shape is seen from both sides of the box that is on it.
#[test]
fn a_face_can_also_stay() {
    let top = face_towards(&cube(), Vec3::Y);
    let extrude = Extrude {
        keeps_faces: true,
        ..pull(Vec3::Y * 2.0)
    };
    let mesh = extrude.apply(&select_faces(cube(), &[top])).unwrap();
    assert_eq!(counts(&mesh), [12, 20, 11]);
    assert_eq!(selected(&mesh), [4, 4, 1]);
    let is_up = |face: &u32| mesh.face_normal(*face) == Vec3::Y;
    assert_eq!((0..11).filter(is_up).count(), 2);
    let flat = extrude.apply(&select_all(grid(1))).unwrap();
    assert_ball(&flat);
}

/// Four sides without a top, then four lines.
#[test]
fn only_the_edges_or_the_vertices_of_a_face_are_extruded() {
    let top = face_towards(&cube(), Vec3::Y);
    let mesh = select_faces(cube(), &[top]);
    let edges = ExtrudeEdges { offset: Vec3::Y };
    let sides = edges.apply(&mesh).unwrap();
    assert_eq!(counts(&sides), [12, 20, 10]);
    assert_eq!(selected(&sides), [4, 4, 0]);
    let vertices = ExtrudeVertices { offset: Vec3::Y };
    let lines = vertices.apply(&mesh).unwrap();
    assert_eq!(counts(&lines), [12, 16, 6]);
    assert_eq!(selected(&lines), [4, 0, 0]);
    let alone = select_vertices(cube(), &[0]);
    assert!(edges.apply(&alone).is_err());
    assert!(vertices.apply(&cube()).is_err());
}

#[test]
fn a_face_is_extruded() {
    let mesh = cube();
    let top = face_towards(&mesh, Vec3::Y);
    let offset = Vec3::Y * 2.0;
    let extruded = pull(offset).apply(&select_faces(mesh, &[top])).unwrap();
    assert_ball(&extruded);
    close(volume(&extruded), 16.0);
    assert_eq!(selected(&extruded), [4, 4, 1]);
}

/// There are six sides around both faces, and nothing between them.
#[test]
fn faces_that_touch_are_extruded_together() {
    let mesh = select_faces(grid(3), &[4, 5]);
    let extruded = pull(Vec3::Y).apply(&mesh).unwrap();
    assert_eq!(extruded.count(Domain::Face), 9 + 6);
    assert_eq!(extruded.count(Domain::Vertex), 16 + 6);
}

#[test]
fn a_flat_face_alone_becomes_a_box() {
    let mesh = select_all(grid(1));
    for offset in [Vec3::Y, Vec3::NEG_Y] {
        let extruded = pull(offset).apply(&mesh).unwrap();
        assert_ball(&extruded);
        close(volume(&extruded), 1.0);
    }
}

#[test]
fn edges_and_vertices_are_extruded() {
    let mesh = grid(1);
    let border = edge_between(&mesh, Vec3::X, Vec3::new(1.0, 0.0, 1.0));
    let extrude = pull(Vec3::X);
    let wider = extrude
        .apply(&select_edges(mesh.clone(), &[border]))
        .unwrap();
    assert_eq!(counts(&wider), [6, 7, 2]);
    assert_eq!(selected(&wider), [2, 1, 0]);
    assert!(wider.face_normal(0).dot(wider.face_normal(1)) > 0.99);
    let line = extrude.apply(&select_vertices(mesh, &[1])).unwrap();
    assert_eq!(counts(&line), [5, 5, 1]);
    assert_eq!(selected(&line), [1, 0, 0]);
}

/// Checks that the faces on both sides of each edge turn the same way.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn assert_even(mesh: &EditMesh) {
    let topology = Topology::new(mesh);
    for edge in 0..mesh.count(Domain::Edge) as u32 {
        if let [one, other] = topology.edge_corners(edge) {
            let [one, other] = [one, other].map(|corner| mesh.corner_vertex(*corner));
            assert_ne!(one, other, "the faces of the edge {edge} turn apart");
        }
    }
}

#[test]
fn the_faces_behind_a_wire_all_turn_the_same_way() {
    let circle = AddCircle::default().apply(&EditMesh::default()).unwrap();
    let crossed = [[0, 2], [1, 2], [1, 3]];
    let places = (0..4).map(|x| Vec3::X * x as f32).collect();
    let line = EditMesh::new(places, &[], &crossed).unwrap();
    for (wire, faces) in [(circle, 32), (line, 3)] {
        let wire = select_all(wire);
        let pulled = Extrude {
            offset: Vec3::Y,
            ..Extrude::default()
        };
        let pulled = pulled.apply(&wire).unwrap();
        assert_eq!(pulled.count(Domain::Face), faces);
        assert_even(&pulled);
        let spin = Spin {
            center: Vec3::Z * 5.0,
            axis: Vec3::X,
            ..Spin::default()
        };
        assert_even(&spin.apply(&wire).unwrap());
    }
}

/// A sheet has nothing behind it, so what is pulled out of it makes a closed shape on either side.
#[test]
fn a_sheet_makes_a_shape_that_looks_outside_whatever_the_way() {
    let sheet = select_all(grid(2));
    for way in [1.0, -1.0] {
        let offset = Vec3::Y * way;
        let even = ExtrudeAlongNormals {
            distance: way,
            is_even: true,
        };
        let repeat = ExtrudeRepeat { steps: 3, offset };
        let keeps = Extrude {
            keeps_faces: true,
            ..pull(offset)
        };
        let all = [
            pull(offset).apply(&sheet),
            keeps.apply(&sheet),
            ExtrudeManifold { offset }.apply(&sheet),
            even.apply(&sheet),
        ];
        for mesh in all.map(Result::unwrap) {
            assert_ball(&mesh);
            close(volume(&mesh), 4.0);
            let heights = mesh.positions().iter().map(|it| it.y * way);
            close(heights.fold(f32::MIN, f32::max), 1.0);
        }
        let repeated = repeat.apply(&sheet).unwrap();
        assert_ball(&repeated);
        close(volume(&repeated), 12.0);
    }
}

/// The sheet is 1 meter away from the axis, and as wide as 2 meters.
#[test]
fn a_sheet_that_turns_makes_a_shape_that_looks_outside() {
    let sheet = select_all(grid(2));
    let stretches = [None, Some(Mat3::from_diagonal(Vec3::new(-1.0, 1.0, 2.0)))];
    for angle in [PI, -PI, TAU, -TAU] {
        for (stretch, steps) in stretches.into_iter().flat_map(|it| [(it, 3), (it, 24)]) {
            for height in [0.0, 1.0] {
                let spin = Spin {
                    steps,
                    angle,
                    axis: Vec3::X,
                    center: Vec3::NEG_Z,
                    height,
                    stretch,
                    ..Spin::default()
                };
                let mesh = spin.apply(&sheet).unwrap();
                assert_closed(&mesh);
                assert!(volume(&mesh) > 1.0, "{spin:?} gives {}", volume(&mesh));
            }
        }
    }
}

/// The side that is pulled looks at the matter that it leaves, so it stays as it is.
#[test]
fn a_face_that_is_pushed_inside_does_not_turn() {
    let top = face_towards(&cube(), Vec3::Y);
    let mesh = select_faces(cube(), &[top]);
    let pit = pull(Vec3::NEG_Y).apply(&mesh).unwrap();
    assert_ball(&pit);
    close(volume(&pit), 4.0);
}

#[test]
fn faces_are_extruded_and_inset_alone() {
    let mesh = select_all(cube());
    let out = ExtrudeFaces { distance: 1.0 }.apply(&mesh).unwrap();
    assert_closed(&out);
    close(volume(&out), 8.0 + 6.0 * 4.0);
    assert_eq!(selected(&out)[2], 6);
    let inset = Inset {
        thickness: 0.5,
        each_face: true,
        ..Inset::default()
    };
    let inset = inset.apply(&mesh).unwrap();
    assert_ball(&inset);
    close(volume(&inset), 8.0);
}

#[test]
fn a_region_is_inset() {
    let mesh = select_faces(grid(4), &[5, 6, 9, 10]);
    let inset = Inset {
        thickness: 0.25,
        depth: 0.5,
        each_face: false,
        ..Inset::default()
    };
    let inset = inset.apply(&mesh).unwrap();
    assert_eq!(inset.count(Domain::Face), 16 + 8);
    let selection = Selection::of(&inset);
    let places = selection
        .elements(Domain::Vertex)
        .map(|vertex| inset.position(vertex));
    for place in places {
        close(place.y, 0.5);
        assert!((place.x - 2.0).abs() < 0.751 && (place.z - 2.0).abs() < 0.751);
    }
}

#[test]
fn an_inset_keeps_loose_edges() {
    let positions = [Vec3::ZERO, Vec3::Z, Vec3::X, Vec3::Y].to_vec();
    let mesh = EditMesh::new(positions, &[vec![0, 1, 2]], &[[0, 3]]).unwrap();
    let inset = Inset {
        thickness: 0.1,
        ..Inset::default()
    };
    let inset = inset.apply(&select_faces(mesh, &[0])).unwrap();
    edge_between(&inset, Vec3::ZERO, Vec3::Y);
}

#[test]
fn a_bevel_cuts_edges_and_corners() {
    let mesh = cube();
    let edge = edge_between(&mesh, Vec3::ONE, Vec3::new(1.0, 1.0, -1.0));
    let mesh = select_edges(mesh, &[edge]);
    let edges = BevelEdges {
        width: 0.5,
        ..BevelEdges::default()
    };
    let beveled = edges.apply(&mesh).unwrap();
    assert_ball(&beveled);
    close(volume(&beveled), 8.0 - 0.125 * 2.0);
    let corners = BevelVertices {
        width: 0.5,
        ..BevelVertices::default()
    };
    let beveled = corners.apply(&mesh).unwrap();
    assert_ball(&beveled);
    assert_eq!(beveled.count(Domain::Face), 8);
}

#[test]
fn a_loop_goes_around() {
    let mesh = cube();
    let edge = edge_between(&mesh, Vec3::ONE, Vec3::new(1.0, -1.0, 1.0));
    let cut = LoopCut {
        edge,
        cuts: 2,
        slide: 0.0,
        ..LoopCut::default()
    };
    let cut = cut.apply(&mesh).unwrap();
    assert_ball(&cut);
    close(volume(&cut), 8.0);
    assert_eq!(counts(&cut), [16, 28, 14]);
    assert_eq!(selected(&cut), [8, 8, 0]);
}

#[test]
fn a_loop_slides_the_same_way_everywhere() {
    let mesh = cube();
    let edge = edge_between(&mesh, Vec3::ONE, Vec3::new(1.0, -1.0, 1.0));
    let gesture = Gesture {
        moved: Vec3::Y * 0.5,
        ..Gesture::default()
    };
    let start = LoopCut {
        edge,
        ..LoopCut::default()
    };
    let cut = start.follow(&mesh, &gesture).apply(&mesh).unwrap();
    let selection = Selection::of(&cut);
    assert_eq!(selected(&cut), [4, 4, 0]);
    for vertex in selection.elements(Domain::Vertex) {
        close(cut.position(vertex).y, 0.5);
    }
}

#[test]
fn faces_are_subdivided() {
    let mesh = select_all(cube());
    let cut = Subdivide {
        cuts: 2,
        ..Subdivide::default()
    }
    .apply(&mesh)
    .unwrap();
    assert_ball(&cut);
    close(volume(&cut), 8.0);
    assert_eq!(cut.count(Domain::Face), 6 * 9);
    assert_eq!(selected(&cut), counts(&cut));

    let triangles = select_all(Triangulate.apply(&mesh).unwrap());
    let cut = Subdivide {
        cuts: 3,
        ..Subdivide::default()
    }
    .apply(&triangles)
    .unwrap();
    assert_ball(&cut);
    assert_eq!(cut.count(Domain::Face), 12 * 16);
    close(volume(&cut), 8.0);
}

/// The corners stay, and the sides swell until the cube is almost a ball.
#[test]
fn a_smooth_subdivision_is_round() {
    let cube = select_all(cube());
    let subdivide = |mesh: &EditMesh, smoothness| {
        let operation = Subdivide {
            cuts: 5,
            smoothness,
            ..Subdivide::default()
        };
        operation.apply(mesh).unwrap()
    };
    let round = subdivide(&cube, 1.0);
    assert_ball(&round);
    let radius = 3.0_f32.sqrt();
    for (vertex, place) in round.positions().iter().enumerate() {
        let far = place.length() / radius;
        let is_corner = vertex < 8;
        assert!((0.95..1.12).contains(&far), "{place}");
        assert!(!is_corner || *place == cube.position(vertex as u32));
    }
    let half = volume(&subdivide(&cube, 0.5));
    assert!(volume(&round) > half && half > 8.0);
    let flat = grid(2);
    let smooth = subdivide(&select_all(flat), 1.0);
    assert!(smooth.positions().iter().all(|place| place.y.abs() < 1e-6));
}

/// A wire that stands on a surface is cut into equal parts.
#[test]
fn a_smooth_subdivision_keeps_wires_straight() {
    let positions = vec![
        Vec3::ZERO,
        Vec3::Z,
        Vec3::new(1.0, 0.0, 1.0),
        Vec3::X,
        Vec3::new(0.5, 2.0, 0.0),
    ];
    let mesh = EditMesh::new(positions, &[vec![0, 1, 2, 3]], &[[0, 4]]).unwrap();
    let operation = Subdivide {
        cuts: 1,
        smoothness: 1.0,
        ..Subdivide::default()
    };
    let cut = operation.apply(&select_all(mesh)).unwrap();
    let middle = Vec3::new(0.25, 1.0, 0.0);
    assert!(cut.positions().contains(&middle));
}

/// Nothing opens, and the same seed gives the same shape.
#[test]
fn a_subdivision_with_noise_moves_the_new_vertices_only() {
    let shape = |mesh: &EditMesh, along_normals, seed| {
        let operation = Subdivide {
            cuts: 3,
            noise: 0.5,
            along_normals,
            seed,
            ..Subdivide::default()
        };
        operation.apply(mesh).unwrap()
    };
    let cube = select_all(cube());
    let rough = shape(&cube, 0.0, 1);
    assert_closed(&rough);
    assert_eq!(rough.positions()[..8], *cube.positions());
    assert_eq!(rough.positions(), shape(&cube, 0.0, 1).positions());
    assert_ne!(rough.positions(), shape(&cube, 0.0, 2).positions());

    let ground = select_all(grid(2));
    let flat = Subdivide {
        cuts: 3,
        ..Subdivide::default()
    };
    let flat = flat.apply(&ground).unwrap();
    let hills = shape(&ground, 1.0, 0);
    let moves = hills.positions().iter().zip(flat.positions());
    let moves: Vec<_> = moves.map(|(new, old)| *new - *old).collect();
    assert!(moves.iter().all(|it| it.x.abs() + it.z.abs() < 1e-5));
    let [down, up] = [f32::min, f32::max].map(|pick| moves.iter().map(|it| it.y).fold(0.0, pick));
    assert!(down < -0.05 && up > 0.05, "{down} {up}");
}

#[test]
fn cuts_keep_texture_coordinates() {
    let mesh = grid(2);
    let all = Subdivide {
        cuts: 2,
        ..Subdivide::default()
    }
    .apply(&select_all(mesh.clone()))
    .unwrap();
    let some = Subdivide::default()
        .apply(&select_edges(mesh.clone(), &[0]))
        .unwrap();
    let ring = LoopCut {
        edge: 0,
        cuts: 3,
        slide: 0.5,
        ..LoopCut::default()
    };
    for mesh in [all, some, ring.apply(&mesh).unwrap()] {
        let uv = mesh.values::<Vec2>(Domain::Corner, names::UV).unwrap();
        for (corner, uv) in (0..).zip(uv) {
            let place = mesh.position(mesh.corner_vertex(corner));
            assert!(uv.distance(Vec2::new(place.x, place.z)) < 1e-5);
        }
    }
}

#[test]
fn what_is_selected_is_deleted() {
    let delete = |mesh: &EditMesh, what| Delete { what }.apply(mesh).unwrap();
    let corner = select_vertices(cube(), &[0]);
    assert_eq!(counts(&delete(&corner, Removed::Vertices)), [7, 9, 3]);
    let edge = select_edges(cube(), &[0]);
    assert_eq!(counts(&delete(&edge, Removed::Edges)), [8, 11, 4]);
    let face = select_faces(cube(), &[0]);
    assert_eq!(counts(&delete(&face, Removed::Faces)), [8, 12, 5]);
    let border = select_faces(grid(2), &[0]);
    assert_eq!(counts(&delete(&border, Removed::Faces)), [8, 10, 3]);
    assert_eq!(counts(&delete(&border, Removed::OnlyFaces)), [9, 12, 3]);
    assert_eq!(selected(&delete(&border, Removed::Faces)), [0, 0, 0]);
    let all = select_all(cube());
    assert_eq!(counts(&delete(&all, Removed::Faces)), [0, 0, 0]);
}

/// Dissolving the line that was cut across a cube leaves nothing behind it. Faces all
/// around another one cannot become a single face, because it would have a hole.
#[test]
fn what_is_selected_is_dissolved() {
    let dissolve = |mesh: &EditMesh, what| {
        Dissolve {
            what,
            ..Dissolve::default()
        }
        .apply(mesh)
    };
    let middle = select_vertices(grid(2), &[4]);
    let one = dissolve(&middle, Elements::Vertices).unwrap();
    assert_eq!(counts(&one), [8, 8, 1]);
    let faces = select_faces(cube(), &[0, 2]);
    let faces = dissolve(&faces, Elements::Faces).unwrap();
    assert_ball(&faces);
    assert_eq!(counts(&faces), [8, 11, 5]);
    let edge = edge_between(&cube(), Vec3::ONE, Vec3::new(1.0, -1.0, 1.0));
    let ring = LoopCut {
        edge,
        ..LoopCut::default()
    };
    let cut = ring.apply(&cube()).unwrap();
    let back = dissolve(&cut, Elements::Edges).unwrap();
    assert_ball(&back);
    assert_eq!(counts(&back), counts(&cube()));
    let keeps = Dissolve {
        what: Elements::Edges,
        keeps_vertices: true,
    };
    assert_eq!(counts(&keeps.apply(&cut).unwrap()), [12, 16, 6]);
    let ring = select_faces(grid(3), &[0, 1, 2, 3, 5, 6, 7, 8]);
    assert!(dissolve(&ring, Elements::Faces).is_err());
}

/// No edge is left to go around the new face.
#[test]
fn a_closed_surface_is_not_dissolved() {
    for what in [Elements::Vertices, Elements::Edges, Elements::Faces] {
        let dissolve = Dissolve {
            what,
            ..Dissolve::default()
        };
        let nothing = dissolve.apply(&select_all(cube()));
        assert!(
            nothing.is_err(),
            "{what:?} {:?}",
            nothing.map(|it| counts(&it))
        );
    }
}

#[test]
fn a_dissolved_vertex_leaves_its_line() {
    let positions = (0..4).map(|x| Vec3::X * x as f32).collect();
    let mut mesh = EditMesh::new(positions, &[], &[[0, 1], [1, 2], [2, 3]]).unwrap();
    mesh.values_mut(Domain::Edge, names::SEAM).fill(true);
    let dissolve = Dissolve::default();
    let line = dissolve.apply(&select_vertices(mesh, &[1, 2])).unwrap();
    assert_eq!(counts(&line), [2, 1, 0]);
    assert!(line.value::<bool>(Domain::Edge, names::SEAM, 0));
}

#[test]
fn holes_are_filled() {
    let mesh = cube();
    let top = face_towards(&mesh, Vec3::Y);
    let vertices: Vec<_> = mesh.face(top).vertices().collect();
    let delete = Delete {
        what: Removed::Faces,
    };
    let open = delete.apply(&select_faces(mesh, &[top])).unwrap();
    let filled = Fill.apply(&select_vertices(open, &vertices)).unwrap();
    assert_ball(&filled);
    close(volume(&filled), 8.0);
    assert_eq!(selected(&filled), [4, 4, 1]);
}

#[test]
fn vertices_are_linked() {
    let positions = [Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0), Vec3::X, Vec3::Z].to_vec();
    let mesh = EditMesh::new(positions, &[], &[]).unwrap();
    let edge = Fill.apply(&select_vertices(mesh.clone(), &[0, 2])).unwrap();
    assert_eq!(counts(&edge), [4, 1, 0]);
    let face = Fill.apply(&select_all(mesh.clone())).unwrap();
    assert_eq!(counts(&face), [4, 4, 1]);
    assert!(face.face_normal(0).y > 0.99);
    assert!(Fill.apply(&select_vertices(mesh, &[0])).is_err());
}

#[test]
fn two_holes_are_bridged() {
    let two = Duplicate {
        offset: Vec3::Y * 5.0,
    }
    .apply(&select_all(cube()))
    .unwrap();
    let faces: Vec<_> = (0..12)
        .filter(|face| {
            let [center, normal] = [two.face_center(*face), two.face_normal(*face)];
            (center.y - 1.0).abs() < 0.01 && normal.y > 0.9
                || (center.y - 4.0).abs() < 0.01 && normal.y < -0.9
        })
        .collect();
    assert_eq!(faces.len(), 2);
    let tunnel = Bridge::default().apply(&select_faces(two, &faces)).unwrap();
    assert_ball(&tunnel);
    close(volume(&tunnel), 4.0 * 7.0);
}

/// Two squares one above the other, which look up or down. The numbers of the first one come first.
///
/// # Arguments
///
/// * `squares` - How high each one is, and whether it looks up.
fn squares_above(squares: [(f32, bool); 2]) -> EditMesh {
    let sheet = grid(1);
    let places = squares.map(|(height, _)| {
        let places = sheet.positions().iter();
        places
            .map(|place| *place + Vec3::Y * height)
            .collect::<Vec<_>>()
    });
    let faces = [0, 1].map(|index| {
        let vertices = sheet.face(0).vertices();
        let mut face: Vec<_> = vertices.map(|it| it + index as u32 * 4).collect();
        if !squares[index].1 {
            face.reverse();
        }
        face
    });
    EditMesh::new(places.concat(), &faces, &[]).unwrap()
}

/// Nothing is around the squares to tell where the sides of the tunnel look.
#[test]
fn faces_without_neighbors_are_bridged() {
    let axis = Vec3::new(0.5, 0.0, 0.5);
    let both = [
        [(0.0, true), (2.0, true)],
        [(2.0, true), (0.0, true)],
        [(0.0, false), (2.0, false)],
        [(0.0, true), (2.0, false)],
        [(2.0, false), (0.0, true)],
    ];
    for squares in both {
        let tunnel = Bridge::default().apply(&select_all(squares_above(squares)));
        let tunnel = tunnel.unwrap();
        assert_eq!(counts(&tunnel), [8, 12, 4], "{squares:?}");
        for face in 0..4 {
            let out = (tunnel.face_center(face) - axis).with_y(0.0);
            let normal = tunnel.face_normal(face);
            assert!(normal.dot(out) > 0.4, "{squares:?} {normal} {out}");
        }
    }
    let disk = AddCircle {
        is_filled: true,
        ..AddCircle::default()
    };
    let disk = disk.apply(&EditMesh::default()).unwrap();
    let alone = Bridge::default().apply(&select_all(disk));
    assert!(alone.is_err());
}

/// The middle vertices of both sheets were only there for the faces that leave.
#[test]
fn what_is_inside_of_bridged_faces_leaves() {
    let low = select_all(grid(2));
    let two = Duplicate { offset: Vec3::Y }.apply(&low).unwrap();
    let tunnel = Bridge::default().apply(&select_all(two)).unwrap();
    assert_eq!(counts(&tunnel), [16, 24, 8]);
}

/// Two sheets side by side, with the line of the first one that is next to the other.
fn two_sheets() -> EditMesh {
    let sheet = grid(2);
    let mut positions = sheet.positions().to_vec();
    positions.extend(sheet.positions().iter().map(|it| *it + Vec3::X * 4.0));
    let faces = [0, 9].map(|first| {
        let faces = sheet.faces();
        faces
            .map(move |face| face.vertices().map(|it| it + first).collect::<Vec<_>>())
            .collect::<Vec<_>>()
    });
    EditMesh::new(positions, &faces.concat(), &[]).unwrap()
}

/// The new faces look up as those of the sheets, and the cuts are lines between them.
#[test]
fn open_lines_are_linked() {
    let mesh = two_sheets();
    let place = |vertex: u32| mesh.position(vertex).x;
    let is_beside = |edge: u32| {
        let ends = mesh.edges()[edge as usize].map(place);
        ends == [2.0; 2] || ends == [4.0; 2]
    };
    let edges: Vec<_> = (0..mesh.count(Domain::Edge) as u32)
        .filter(|it| is_beside(*it))
        .collect();
    let selected = select_edges(mesh.clone(), &edges);
    let bridge = Bridge {
        cuts: 1,
        ..Bridge::default()
    };
    let linked = bridge.apply(&selected).unwrap();
    assert_eq!(linked.count(Domain::Face), 8 + 4);
    assert_eq!(linked.count(Domain::Vertex), 18 + 3);
    let faces = 0..linked.count(Domain::Face) as u32;
    assert!(
        faces
            .into_iter()
            .all(|face| linked.face_normal(face).y > 0.99)
    );
    let merged = Bridge {
        merges: true,
        merges_at: 0.25,
        ..Bridge::default()
    };
    let merged = merged.apply(&selected).unwrap();
    assert_eq!(counts(&merged), [15, 22, 8]);
    assert_eq!(
        merged.positions().iter().filter(|it| it.x == 2.5).count(),
        3
    );
    assert!(bridge.apply(&select_edges(mesh, &edges[..1])).is_err());
}

/// The sides of the tunnel leave a small end and a large one straight out.
#[test]
fn a_tunnel_can_be_cut_and_curved() {
    let ring = |size: f32, y: f32| {
        [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]]
            .map(|[x, z]| Vec3::new(x * size, y, z * size))
    };
    let positions = [ring(1.0, 0.0), ring(2.0, 4.0)].concat();
    let wires: Vec<_> = (0..8).map(|it| [it, it / 4 * 4 + (it + 1) % 4]).collect();
    let mesh = select_all(EditMesh::new(positions, &[], &wires).unwrap());
    let sizes = |smoothness| {
        let bridge = Bridge {
            cuts: 3,
            smoothness,
            ..Bridge::default()
        };
        let tunnel = bridge.apply(&mesh).unwrap();
        assert_eq!(counts(&tunnel), [20, 36, 16]);
        [8, 12, 16].map(|vertex| tunnel.position(vertex).x.abs())
    };
    assert_eq!(sizes(0.0), [1.25, 1.5, 1.75]);
    let [low, middle, high] = sizes(1.0);
    assert!(low < 1.2 && high > 1.8, "{low} {high}");
    close(middle, 1.5);
}

/// The end that is the closest goes with the closest one, even when the lines turn away from each other.
#[test]
fn lines_that_turn_away_are_not_crossed() {
    let positions = [[-1.0, 0.0], [-2.0, 0.0], [0.5, 0.87], [1.0, 1.73]];
    let positions = positions.map(|[x, z]| Vec3::new(x, 0.0, z));
    let mesh = EditMesh::new(positions.to_vec(), &[], &[[0, 1], [2, 3]]).unwrap();
    let mesh = select_all(mesh);
    let linked = Bridge::default().apply(&mesh).unwrap();
    let has_edge = |ends: [u32; 2]| linked.edges().contains(&ends);
    assert!(has_edge([0, 2]) && has_edge([1, 3]));
    let again = Bridge::default().apply(&select_edges(linked, &[0, 1]));
    assert!(again.is_err());
    let turned = Bridge {
        twist: 1,
        ..Bridge::default()
    };
    let turned = turned.apply(&mesh).unwrap();
    assert!(turned.edges().contains(&[0, 3]));
}

/// The top of a sheet with two holes: the tunnel leaves them upwards.
#[test]
fn a_handle_goes_over_a_surface() {
    let mesh = select_faces(grid(5), &[11, 13]);
    let handle = Bridge {
        cuts: 3,
        smoothness: 1.0,
        ..Bridge::default()
    };
    let handle = handle.apply(&mesh).unwrap();
    let new = &handle.positions()[36..];
    assert_eq!(new.len(), 12);
    assert!(new.iter().all(|place| place.y > 0.1), "{new:?}");
}

/// The front of the top is twice as wide as its back: an even line has the distance of the front everywhere.
#[test]
fn a_loop_follows_the_one_beside_it() {
    let corners = [[0.0, 0.0], [4.0, 0.0], [2.0, -1.0], [0.0, -1.0]];
    let corners = corners.map(|[x, z]| Vec3::new(x, 0.0, z));
    let mesh = EditMesh::new(corners.to_vec(), &[(0..4).collect()], &[]).unwrap();
    let edge = edge_between(&mesh, corners[0], corners[1]);
    let places = |is_even, flips| {
        let cut = LoopCut {
            edge,
            slide: -0.5,
            is_even,
            flips,
            ..LoopCut::default()
        };
        let mesh = cut.apply(&mesh).unwrap();
        [4, 5].map(|vertex| mesh.position(vertex).x)
    };
    assert_eq!(places(false, false), [1.0, 0.5]);
    assert_eq!(places(true, false), [1.0, 1.0]);
    let [near, far] = places(true, true);
    assert!(near == 1.0 && far < 0.01, "{near} {far}");
}

#[test]
fn vertices_are_merged() {
    let mesh = cube();
    let top: Vec<_> = mesh.face(face_towards(&mesh, Vec3::Y)).vertices().collect();
    let pyramid = Merge::default()
        .apply(&select_vertices(mesh.clone(), &top))
        .unwrap();
    assert_ball(&pyramid);
    close(volume(&pyramid), 8.0 / 3.0);
    assert_eq!(selected(&pyramid), [1, 0, 0]);

    let edges = [Vec3::new(-1.0, 1.0, 1.0), Vec3::new(-1.0, -1.0, -1.0)];
    let edges = edges.map(|a| edge_between(&mesh, a, Vec3::new(1.0, a.y, a.z)));
    let merge = Merge {
        place: MergeAt::EachPart,
        ..Merge::default()
    };
    let merged = merge.apply(&select_edges(mesh, &edges)).unwrap();
    assert_eq!(merged.count(Domain::Vertex), 6);
    assert_ball(&merged);
}

#[test]
fn split_faces_are_merged_again() {
    let mesh = select_faces(cube(), &[1]);
    let split = Split.apply(&mesh).unwrap();
    assert_eq!(counts(&split), [12, 16, 6]);
    assert_eq!(selected(&split), [4, 4, 1]);
    let merged = MergeClose::default().apply(&select_all(split)).unwrap();
    assert_ball(&merged);
}

#[test]
fn faces_are_turned() {
    let flipped = Flip.apply(&select_all(cube())).unwrap();
    close(volume(&flipped), -8.0);
    let mixed = Flip.apply(&select_faces(cube(), &[1, 4])).unwrap();
    let mixed = select_all(mixed);
    let outside = MakeConsistent::default().apply(&mixed).unwrap();
    assert_ball(&outside);
    close(volume(&outside), 8.0);
    let inside = MakeConsistent { inside: true }.apply(&mixed).unwrap();
    close(volume(&inside), -8.0);
}

#[test]
fn shapes_are_added_to_the_mesh() {
    let mesh = grid(1);
    let shapes: [(EditMesh, f32); 7] = [
        (AddCube::default().apply(&mesh).unwrap(), 1.0),
        (
            AddRoundCube {
                segments: 40,
                ..AddRoundCube::default()
            }
            .apply(&mesh)
            .unwrap(),
            PI / 6.0,
        ),
        (
            AddSphere {
                segments: 200,
                rings: 100,
                ..AddSphere::default()
            }
            .apply(&mesh)
            .unwrap(),
            PI / 6.0,
        ),
        (
            AddCylinder {
                vertices: 200,
                ..AddCylinder::default()
            }
            .apply(&mesh)
            .unwrap(),
            PI / 4.0,
        ),
        (
            AddCone {
                vertices: 200,
                ..AddCone::default()
            }
            .apply(&mesh)
            .unwrap(),
            PI / 12.0,
        ),
        (
            AddCone {
                radius: 0.0,
                top_radius: 0.5,
                vertices: 200,
                ..AddCone::default()
            }
            .apply(&mesh)
            .unwrap(),
            PI / 12.0,
        ),
        (
            AddTorus {
                segments: 200,
                sides: 100,
                ..AddTorus::default()
            }
            .apply(&mesh)
            .unwrap(),
            TAU * 0.5 * PI * 0.125 * 0.125,
        ),
    ];
    for (shape, expected) in shapes {
        let [vertices, _, faces] = selected(&shape);
        assert_eq!(
            [vertices + 4, faces + 1],
            [shape.count(Domain::Vertex), shape.count(Domain::Face)]
        );
        let delete = Delete::default();
        let alone = InvertSelection::default().apply(&shape).unwrap();
        let alone = delete.apply(&alone).unwrap();
        assert_closed(&alone);
        let volume = volume(&alone);
        assert!(
            (volume - expected).abs() < 0.01 * expected,
            "{volume} is not {expected}"
        );
        let uv = alone.values::<Vec2>(Domain::Corner, names::UV).unwrap();
        let is_inside =
            |uv: &Vec2| uv.cmpge(Vec2::splat(-1e-5)).all() && uv.cmple(Vec2::splat(1.00001)).all();
        assert!(uv.iter().all(is_inside));
    }
}

#[test]
fn a_shape_goes_where_it_is_asked() {
    let at = Placement {
        center: Vec3::new(1.0, 2.0, 3.0),
        turn: Vec3::new(90.0, 0.0, 90.0),
        scale: Vec3::new(2.0, 4.0, -6.0),
        stretch: None,
    };
    let cube = AddCube {
        at,
        ..AddCube::default()
    };
    let mesh = cube.apply(&EditMesh::default()).unwrap();
    close(volume(&mesh), 48.0);
    let size = |axis: usize| {
        let places = mesh.positions().iter().map(|it| it[axis] - at.center[axis]);
        places.fold(0.0_f32, |size, place| size.max(place.abs() * 2.0))
    };
    close(size(0), 6.0);
    close(size(1), 2.0);
    close(size(2), 4.0);
}

/// The object is turned and stretched. The cube is still a cube in the world.
#[test]
fn a_shape_keeps_its_angles_in_a_stretched_object() {
    let stretch = Mat3::from_diagonal(Vec3::new(3.0, 1.0, -1.0)) * Mat3::from_rotation_y(0.7);
    let cube = AddCube {
        at: Placement {
            turn: Vec3::new(20.0, 30.0, 0.0),
            stretch: Some(stretch),
            ..Placement::default()
        },
        ..AddCube::default()
    };
    let mesh = cube.apply(&EditMesh::default()).unwrap();
    close(volume(&mesh), 1.0 / 3.0);
    for [start, end] in mesh.edges() {
        let along = mesh.position(*end) - mesh.position(*start);
        close((stretch * along).length(), 1.0);
    }
}

#[test]
fn flat_shapes_look_up() {
    let nothing = EditMesh::default();
    let disk = AddCircle {
        is_filled: true,
        ..AddCircle::default()
    };
    let flat = [
        AddPlane::default().apply(&nothing).unwrap(),
        AddGrid::default().apply(&nothing).unwrap(),
        disk.apply(&nothing).unwrap(),
    ];
    for mesh in flat {
        let mut faces = 0..mesh.count(Domain::Face) as u32;
        assert!(faces.all(|face| mesh.face_normal(face).y > 0.99));
    }
    let circle = AddCircle::default().apply(&nothing).unwrap();
    assert_eq!(counts(&circle), [32, 32, 0]);
}

/// The number is a distance along the direction of the face, or along the axis that was
/// chosen.
#[test]
fn a_written_number_is_followed() {
    let mesh = select_faces(cube(), &[face_towards(&cube(), Vec3::Y)]);
    let gesture = Gesture {
        typed: Some(3.0),
        ..Gesture::default()
    };
    let extrude = Extrude::default();
    assert!(
        extrude
            .follow(&mesh, &gesture)
            .offset
            .distance(Vec3::Y * 3.0)
            < 1e-5
    );
    let gesture = Gesture {
        limit: Some(Limit::Axis(Vec3::X)),
        ..gesture
    };
    assert_eq!(extrude.follow(&mesh, &gesture).offset, Vec3::X * 3.0);
}

/// The largest distance to the axis Y of the vertices that are the highest.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn top_radius(mesh: &EditMesh) -> f32 {
    let positions = mesh.positions().iter();
    let high = positions.clone().map(|it| it.y).fold(f32::MIN, f32::max);
    let top = positions.filter(|it| (it.y - high).abs() < 1e-4);
    top.map(|it| it.xz().length()).fold(0.0, f32::max)
}

#[test]
fn round_shapes_have_room_for_a_bevel() {
    let cylinder = AddCylinder::default().apply(&EditMesh::default()).unwrap();
    let top = cylinder.face_center(0).y.max(0.0);
    let positions = cylinder.positions();
    let highest = positions.iter().map(|it| it.y).fold(top, f32::max);
    let is_top = |vertex: u32| (positions[vertex as usize].y - highest).abs() < 1e-4;
    let vertices = 0..cylinder.count(Domain::Vertex) as u32;
    let rim: Vec<_> = vertices.filter(|vertex| is_top(*vertex)).collect();
    let cylinder = select_vertices(cylinder.clone(), &rim);
    let width = 0.2;
    let bevel = BevelEdges {
        width,
        ..BevelEdges::default()
    };
    let beveled = bevel.apply(&cylinder).unwrap();
    assert!((top_radius(&beveled) - 0.3).abs() < 5e-3);
    let selection = Selection::of(&beveled);
    assert_eq!(selection.elements(Domain::Face).count(), rim.len());
    let each_face = |each_face| {
        let inset = Inset {
            thickness: width,
            each_face,
            ..Inset::default()
        };
        let mesh = inset.apply(&cylinder).unwrap();
        let selection = Selection::of(&mesh);
        let inside = selection.elements(Domain::Vertex);
        inside
            .map(|it| mesh.position(it).xz().length())
            .fold(0.0, f32::max)
    };
    assert!((each_face(true) - each_face(false)).abs() < 1e-3);
}

/// A hollow corner gets a little more, and the others lose some.
#[test]
fn a_bevel_stays_inside_a_hollow_face() {
    let corners = [[0, 0], [2, 0], [2, 1], [1, 1], [1, 2], [0, 2]];
    let corners = corners.map(|[x, z]| Vec3::new(x as f32, 0.0, -z as f32));
    let flat = EditMesh::new(corners.to_vec(), &[(0..6).collect()], &[]).unwrap();
    let offset = Vec3::Y;
    let extrude = pull(offset);
    let solid = extrude.apply(&select_all(flat)).unwrap();
    let before = volume(&solid).abs();
    let bevel = BevelEdges {
        width: 0.1,
        ..BevelEdges::default()
    };
    let beveled = bevel.apply(&select_all(solid)).unwrap();
    let after = volume(&beveled).abs();
    assert!(
        after < before && after > before * 0.9,
        "{after} of {before}"
    );
    let inside = |it: &&Vec3| (1.05..1.95).contains(&it.x) && (1.05..1.95).contains(&-it.z);
    assert_eq!(beveled.positions().iter().find(inside), None);
}

#[test]
fn faces_that_touch_at_a_corner_are_inset_apart() {
    let mesh = select_faces(grid(2), &[0, 3]);
    let inset = Inset {
        thickness: 0.2,
        ..Inset::default()
    };
    let mesh = inset.apply(&mesh).unwrap();
    let faces: Vec<_> = Selection::of(&mesh).elements(Domain::Face).collect();
    assert_eq!(faces.len(), 2);
    let areas = faces.into_iter().map(|face| {
        let corners = mesh.face(face);
        let corners = corners.vertices().map(|it| mesh.position(it));
        let corners: Vec<_> = corners.collect();
        newell_normal(corners.into_iter()).length()
    });
    areas.for_each(|area| assert!((area / 2.0 - 0.36).abs() < 1e-4, "{area}"));
}

#[test]
fn a_face_is_not_added_twice() {
    let ring: Vec<u32> = cube().face(0).vertices().collect();
    assert!(Fill.apply(&select_vertices(cube(), &ring)).is_err());
    assert!(Fill.apply(&select_all(cube())).is_err());
    assert!(Fill.apply(&select_all(grid(1))).is_err());
}

#[test]
fn cuts_that_are_too_many_are_refused() {
    let mesh = select_all(grid(50));
    assert!(
        Subdivide {
            cuts: 500,
            ..Subdivide::default()
        }
        .apply(&mesh)
        .is_err()
    );
}

/// Around some vertices, crossing an edge comes back to the same face.
#[test]
fn a_bevel_ends_when_a_face_is_turned_over() {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for face in 0..6 {
            let mixed = select_all(Flip.apply(&select_faces(cube(), &[face])).unwrap());
            let edges = BevelEdges {
                width: 0.1,
                ..BevelEdges::default()
            };
            let vertices = BevelVertices {
                width: 0.1,
                ..BevelVertices::default()
            };
            assert!(edges.apply(&mixed).is_ok());
            assert!(vertices.apply(&mixed).is_ok());
        }
        sender.send(()).unwrap();
    });
    let limit = std::time::Duration::from_secs(20);
    assert_eq!(receiver.recv_timeout(limit), Ok(()), "it never ends");
}

/// Modifiers mix what is selected with what is not, each kind of element on its own.
#[test]
fn what_was_welded_can_be_extruded() {
    let line = |x: f32| [0.0, 1.0].map(|z| Vec3::new(x, 0.0, z));
    let [[a, b], [d, c]] = [0.0, 1.0].map(line);
    let [f, e] = line(2.0);
    let faces = [vec![0, 1, 2, 3], vec![4, 5, 6, 7]];
    let mesh = EditMesh::new(vec![a, b, c, d, d, c, e, f], &faces, &[]).unwrap();
    let mesh = mesh_tools_types::weld(&select_faces(mesh, &[1]), 1e-3, |_| true);
    let selection = Selection::of(&mesh);
    assert_eq!(selection, Selection::of_faces(&mesh, |face| face == 1));
    let offset = Vec3::Y;
    assert!(pull(offset).apply(&mesh).is_ok());
}

#[test]
fn a_side_without_length_does_not_remove_the_thickness() {
    let mesh = select_faces(cube(), &[3]);
    let mesh = Extrude::default().apply(&mesh).unwrap();
    let topology = edit_mesh_types::Topology::new(&mesh);
    for direction in mesh_tools_types::thickness_directions(&mesh, &topology, |_| true) {
        assert!(direction.length() > 0.9, "{direction}");
    }
}

/// The holes are side by side in the same sheet, so the new faces make a handle over it. The shortest links would go
/// through each other and turn half of the faces over.
#[test]
fn a_handle_looks_to_the_same_side_as_the_sheet() {
    let mut sheet = grid(5);
    let holes = [6, 8].map(|face| sheet.face(face).vertices().collect::<Vec<_>>());
    for vertex in holes.concat() {
        sheet.positions_mut()[vertex as usize].y += 0.5;
    }
    let handle = Bridge::default()
        .apply(&select_faces(sheet, &[6, 8]))
        .unwrap();
    assert_eq!(counts(&handle)[2], 25 - 2 + 4);
    let topology = Topology::new(&handle);
    for edge in 0..handle.count(Domain::Edge) as u32 {
        if let [one, other] = topology.edge_corners(edge) {
            assert_ne!(handle.corner_vertex(*one), handle.corner_vertex(*other));
        }
    }
}

/// The height is written below 0 in the panel, or drawn that way.
#[test]
fn what_goes_down_looks_outside_too() {
    for height in [2.0, -2.0] {
        let cylinder = AddCylinder {
            height,
            ..AddCylinder::default()
        };
        let cone = AddCone {
            height,
            ..AddCone::default()
        };
        let shapes = [
            cylinder.apply(&EditMesh::default()),
            cone.apply(&EditMesh::default()),
        ];
        for shape in shapes.map(Result::unwrap) {
            assert_ball(&shape);
            assert!(volume(&shape) > 0.1, "{}", volume(&shape));
        }
    }
}

/// The faces on both sides of these edges ask for opposite ways, and the ones of the grid do not come in order.
#[test]
fn a_line_inside_of_a_surface_leaves_faces_that_all_turn_the_same_way() {
    let flat = grid(3);
    for start in 0..4 {
        let edges: Vec<_> = (start..flat.count(Domain::Edge) as u32)
            .step_by(4)
            .collect();
        let pulled = pull(Vec3::Y)
            .apply(&select_edges(flat.clone(), &edges))
            .unwrap();
        let topology = Topology::new(&pulled);
        for edge in 0..pulled.count(Domain::Edge) as u32 {
            if let [one, other] = topology.edge_corners(edge) {
                assert_ne!(pulled.corner_vertex(*one), pulled.corner_vertex(*other));
            }
        }
    }
}
