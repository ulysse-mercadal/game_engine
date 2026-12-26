//! Operations that keep every vertex: moves, marks and selection.

use edit_mesh_types::{Domain, EditMesh, names};
use glam::{Mat3, Vec3};
use mesh_operations::*;
use mesh_testing::{cube, grid};
use mesh_tools_types::Selection;
use modeling_types::{Gesture, Limit, Operation};
use std::f32::consts::FRAC_PI_2;

/// The mesh with only these vertices selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `vertices` - The vertices.
fn select(mut mesh: EditMesh, vertices: &[u32]) -> EditMesh {
    let selection = Selection::of_vertices(&mesh, |vertex| vertices.contains(&vertex));
    selection.write(&mut mesh);
    mesh
}

/// The elements that are selected.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `domain` - The kind of element.
fn selected(mesh: &EditMesh, domain: Domain) -> Vec<u32> {
    Selection::of(mesh).elements(domain).collect()
}

/// Checks that two points are almost at the same place.
///
/// # Arguments
///
/// * `a` - The first point.
/// * `b` - The second point.
fn assert_near(a: Vec3, b: Vec3) {
    assert!(a.distance(b) < 1e-4, "{a} is not {b}");
}

#[test]
fn vertices_move() {
    let mesh = select(grid(2), &[4]);
    let gesture = Gesture {
        moved: Vec3::new(1.0, 2.0, 3.0),
        limit: Some(Limit::Plane(Vec3::Y)),
        ..Gesture::default()
    };
    let moved = Move::default()
        .follow(&mesh, &gesture)
        .apply(&mesh)
        .unwrap();
    assert_near(
        moved.position(4) - mesh.position(4),
        Vec3::new(1.0, 0.0, 3.0),
    );
    assert_eq!(moved.position(3), mesh.position(3));
}

/// The vertex on the diagonal is closer in a straight line than along the edges.
#[test]
fn a_spread_moves_what_is_around() {
    let mesh = select(grid(4), &[12]);
    for follows_edges in [false, true] {
        let spread = Spread {
            radius: 1.5,
            follows_edges,
            ..Spread::default()
        };
        let offset = Vec3::Y;
        let moved = Move {
            offset,
            spread,
            ..Move::default()
        }
        .apply(&mesh)
        .unwrap();
        assert_near(moved.position(12), mesh.position(12) + Vec3::Y);
        assert!((0.1..0.9).contains(&moved.position(11).y));
        assert_eq!(moved.position(10).y, 0.0);
        assert_eq!(moved.position(6).y > 0.0, !follows_edges);
    }
}

#[test]
fn vertices_turn_and_grow_around_their_center() {
    let mesh = select(grid(1), &[0, 1, 2, 3]);
    let center = Vec3::new(0.5, 0.0, 0.5);
    let gesture = Gesture {
        center,
        angle: FRAC_PI_2,
        scale: 3.0,
        view: Vec3::Y,
        ..Gesture::default()
    };
    let turned = Rotate::default()
        .follow(&mesh, &gesture)
        .apply(&mesh)
        .unwrap();
    assert_near(turned.position(0), Vec3::Z);
    let limit = Some(Limit::Axis(Vec3::X));
    let gesture = Gesture { limit, ..gesture };
    let wider = Resize::default()
        .follow(&mesh, &gesture)
        .apply(&mesh)
        .unwrap();
    assert_near(wider.position(0), Vec3::new(-1.0, 0.0, 0.0));
}

/// The object is four times as wide, so a quarter of a turn makes the mesh thin and tall.
#[test]
fn vertices_turn_as_they_are_seen_in_a_stretched_object() {
    let mesh = select(grid(1), &[0, 1, 2, 3]);
    let gesture = Gesture {
        angle: FRAC_PI_2,
        view: Vec3::Y,
        object: Mat3::from_diagonal(Vec3::new(4.0, 1.0, 1.0)),
        ..Gesture::default()
    };
    let turned = Rotate::default().follow(&mesh, &gesture);
    let turned = turned.apply(&mesh).unwrap();
    for (before, after) in mesh.positions().iter().zip(turned.positions()) {
        let seen = gesture.object * *before;
        assert_near(gesture.object * *after, Vec3::new(seen.z, seen.y, -seen.x));
    }
}

#[test]
fn vertices_are_pushed_and_smoothed() {
    let mesh = select(cube(), &[0, 1, 2, 3, 4, 5, 6, 7]);
    let push = PushAlongNormals {
        distance: 1.0,
        ..PushAlongNormals::default()
    };
    let larger = push.apply(&mesh).unwrap();
    assert_near(larger.position(7), Vec3::splat(2.0));
    let uneven = PushAlongNormals {
        is_even: false,
        ..push
    };
    let larger = uneven.apply(&mesh).unwrap();
    assert_near(larger.position(7), Vec3::splat(1.0 + 1.0 / 3.0_f32.sqrt()));
    let smaller = SmoothVertices::default().apply(&mesh).unwrap();
    assert!(smaller.position(7).length() < mesh.position(7).length());
}

#[test]
fn edges_and_faces_are_marked() {
    let mesh = select(cube(), &[0, 1]);
    let edge = selected(&mesh, Domain::Edge)[0];
    let marked = MarkSeam::default().apply(&mesh).unwrap();
    let marked = MarkSharp::default().apply(&marked).unwrap();
    let marked = Crease { amount: 0.5 }.apply(&marked).unwrap();
    assert!(marked.value::<bool>(Domain::Edge, names::SEAM, edge));
    assert!(marked.value::<bool>(Domain::Edge, names::SHARP, edge));
    assert_eq!(marked.value::<f32>(Domain::Edge, names::CREASE, edge), 0.5);
    let seams = marked.values::<bool>(Domain::Edge, names::SEAM).unwrap();
    assert_eq!(seams.iter().filter(|is_seam| **is_seam).count(), 1);
    let cleared = MarkSeam { is_seam: false }.apply(&marked).unwrap();
    assert!(!cleared.value::<bool>(Domain::Edge, names::SEAM, edge));

    let all = SelectAll::default().apply(&mesh).unwrap();
    let smooth = Shade::default().apply(&all).unwrap();
    assert!(smooth.value::<bool>(Domain::Face, names::SMOOTH, 5));
    assert!(Shade::default().apply(&mesh).is_err());
}

#[test]
fn the_selection_grows_and_shrinks() {
    let mesh = select(grid(4), &[12]);
    let grown = Grow.apply(&mesh).unwrap();
    assert_eq!(selected(&grown, Domain::Vertex).len(), 9);
    assert_eq!(selected(&grown, Domain::Face).len(), 4);
    let back = Shrink.apply(&grown).unwrap();
    assert_eq!(selected(&back, Domain::Vertex), [12]);
    let others = InvertSelection::default().apply(&mesh).unwrap();
    assert_eq!(selected(&others, Domain::Vertex).len(), 24);
}

#[test]
fn a_loop_is_selected() {
    let mesh = grid(3);
    let middle = mesh
        .edges()
        .iter()
        .position(|ends| *ends == [5, 6])
        .unwrap() as u32;
    let line = SelectLoop {
        edge: Some(middle),
        ..SelectLoop::default()
    };
    let chosen = line.apply(&mesh).unwrap();
    assert_eq!(selected(&chosen, Domain::Vertex), [4, 5, 6, 7]);
    let ring = SelectLoop {
        is_ring: true,
        ..line.clone()
    };
    assert_eq!(selected(&ring.apply(&mesh).unwrap(), Domain::Edge).len(), 4);
    let faces = SelectLoop {
        faces: true,
        adds: true,
        ..line
    };
    assert_eq!(
        selected(&faces.apply(&chosen).unwrap(), Domain::Face).len(),
        3
    );
}

#[test]
fn whole_parts_are_selected() {
    let mesh = SelectAll::default().apply(&cube()).unwrap();
    let two = Duplicate {
        offset: Vec3::X * 5.0,
    }
    .apply(&mesh)
    .unwrap();
    let linked = SelectLinked::default()
        .apply(&select(two.clone(), &[9]))
        .unwrap();
    assert_eq!(
        selected(&linked, Domain::Vertex),
        (8..16).collect::<Vec<_>>()
    );
    let both = SelectLinked { from: Some(0) }.apply(&linked).unwrap();
    assert_eq!(selected(&both, Domain::Vertex).len(), 16);
    assert!(SelectLinked { from: Some(99) }.apply(&two).is_err());
}

/// The vertices of a hidden face that the faces next to it still use stay. The others
/// are hidden with it.
#[test]
fn what_is_hidden_comes_back() {
    let mesh = select(grid(3), &[0, 1, 4, 5]);
    let faces = HideSelected {
        what: Elements::Faces,
        others: false,
    };
    let hidden = faces.apply(&mesh).unwrap();
    assert!(hidden.value::<bool>(Domain::Face, names::HIDDEN, 0));
    assert!(!hidden.value::<bool>(Domain::Vertex, names::HIDDEN, 5));
    assert!(hidden.value::<bool>(Domain::Vertex, names::HIDDEN, 0));
    let all = SelectAll::default().apply(&hidden).unwrap();
    assert_eq!(selected(&all, Domain::Face).len(), 8);
    let shown = Shown.apply(&hidden).unwrap();
    assert!(shown.values::<bool>(Domain::Face, names::HIDDEN).is_none());
    assert_eq!(selected(&shown, Domain::Face), [0]);

    let alone = HideSelected {
        others: true,
        ..faces
    }
    .apply(&mesh)
    .unwrap();
    let all = SelectAll::default().apply(&alone).unwrap();
    assert_eq!(selected(&all, Domain::Face), [0]);
}

#[test]
fn nothing_happens_without_a_selection() {
    let mesh = cube();
    assert!(Move::default().apply(&mesh).is_err());
    assert!(Delete::default().apply(&mesh).is_err());
    assert!(Grow.apply(&mesh).is_err());
}

#[test]
fn hiding_takes_what_needs_it() {
    let hidden = |mesh: &EditMesh, domain| {
        let hidden = mesh.values::<bool>(domain, names::HIDDEN).unwrap();
        hidden.iter().filter(|it| **it).count()
    };
    let hide = |what, mesh: &EditMesh| {
        let hide = HideSelected {
            what,
            others: false,
        };
        let mesh = hide.apply(mesh).unwrap();
        [Domain::Vertex, Domain::Edge, Domain::Face].map(|domain| hidden(&mesh, domain))
    };
    let one = select(grid(2), &[4]);
    assert_eq!(hide(Elements::Vertices, &one), [1, 4, 4]);
    let side = select(grid(2), &[4, 5]);
    assert_eq!(hide(Elements::Edges, &side), [0, 1, 2]);
    let corner = select(grid(2), &[0, 1, 3, 4]);
    assert_eq!(hide(Elements::Faces, &corner), [1, 2, 1]);
}

#[test]
fn inverting_follows_what_the_user_selects() {
    let mesh = select(grid(3), &[5, 6]);
    let invert = |what| InvertSelection { what }.apply(&mesh).unwrap();
    assert_eq!(selected(&invert(Elements::Edges), Domain::Edge).len(), 23);
    assert_eq!(
        selected(&invert(Elements::Vertices), Domain::Vertex).len(),
        14
    );
}

#[test]
fn hidden_vertices_do_not_follow() {
    let mut mesh = select(grid(4), &[12]);
    mesh.values_mut::<bool>(Domain::Vertex, names::HIDDEN)[11] = true;
    let spread = Spread {
        radius: 1.5,
        follows_edges: false,
        ..Spread::default()
    };
    let offset = Vec3::Y;
    let moved = Move {
        offset,
        spread,
        ..Move::default()
    }
    .apply(&mesh)
    .unwrap();
    assert_eq!(moved.position(11).y, 0.0);
    assert!(moved.position(13).y > 0.0);
}

#[test]
fn the_thickness_of_a_skin_grows_from_what_it_is() {
    let mesh = select(cube(), &[0]);
    let twice = ChangeThickness { times: 2.0 };
    let changed = twice.apply(&twice.apply(&mesh).unwrap()).unwrap();
    let values = changed.values::<f32>(Domain::Vertex, names::THICKNESS);
    assert_eq!(values.unwrap()[..2], [4.0, 1.0]);
    let none = ChangeThickness { times: 0.0 }.apply(&changed).unwrap();
    let values = none.values::<f32>(Domain::Vertex, names::THICKNESS);
    assert!(values.unwrap()[0] > 0.0);
    assert!(ChangeThickness { times: f32::NAN }.apply(&mesh).is_err());
}
