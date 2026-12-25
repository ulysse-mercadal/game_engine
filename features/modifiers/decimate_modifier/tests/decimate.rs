use decimate_modifier::{Decimate, Method};
use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Vec2, Vec3};
use mesh_testing::{assert_closed, ball, cube, grid, volume};
use modeling_types::{Modifier, Places};

/// The mesh once the modifier is applied.
///
/// # Arguments
///
/// * `decimate` - The settings.
/// * `mesh` - The mesh before.
fn apply(decimate: &Decimate, mesh: &EditMesh) -> EditMesh {
    decimate.apply(mesh, &Places::default()).unwrap()
}

/// The settings to remove edges.
///
/// # Arguments
///
/// * `ratio` - How many triangles are left.
fn to_ratio(ratio: f32) -> Decimate {
    Decimate {
        ratio,
        ..Decimate::default()
    }
}

/// How many triangles the faces would be cut in.
///
/// # Arguments
///
/// * `mesh` - The one with the faces.
fn triangles(mesh: &EditMesh) -> usize {
    mesh.faces().map(|face| face.len() - 2).sum()
}

#[test]
fn a_ball_stays_round_with_a_tenth_of_its_faces() {
    let ball = ball(32);
    let result = apply(&to_ratio(0.1), &ball);
    assert_closed(&result);
    let wanted = triangles(&ball) / 10;
    assert!(triangles(&result).abs_diff(wanted) <= 1);
    let ratio = volume(&result) / volume(&ball);
    assert!((ratio - 1.0).abs() < 0.02, "{ratio}");
    assert!(
        result
            .positions()
            .iter()
            .all(|it| (it.length() - 1.0).abs() < 0.05)
    );
}

#[test]
fn a_ratio_of_one_changes_nothing() {
    assert_eq!(apply(&to_ratio(1.0), &ball(8)), ball(8));
    let cut = Decimate {
        triangulate: true,
        ..to_ratio(1.0)
    };
    let result = apply(&cut, &cube());
    assert_eq!(result.count(Domain::Face), 12);
    assert_closed(&result);
}

#[test]
fn a_solid_never_becomes_flat() {
    let result = apply(&to_ratio(0.0), &ball(16));
    assert_closed(&result);
    assert!(volume(&result) > 0.3, "{}", volume(&result));
}

#[test]
fn a_flat_grid_keeps_its_border_and_its_texture() {
    let result = apply(&to_ratio(0.05), &grid(12));
    let corners = [(0.0, 0.0), (0.0, 12.0), (12.0, 0.0), (12.0, 12.0)];
    for (x, z) in corners {
        let mut positions = result.positions().iter();
        assert!(positions.any(|it| it.distance(Vec3::new(x, 0.0, z)) < 1e-3));
    }
    assert!(triangles(&result) <= 16);
    let uv = result.values::<Vec2>(Domain::Corner, names::UV).unwrap();
    for (corner, uv) in (0..).zip(uv) {
        let position = result.position(result.corner_vertex(corner));
        let gap = uv.distance(Vec2::new(position.x, position.z));
        assert!(gap < 0.05, "{gap}");
    }
}

#[test]
fn what_did_not_change_keeps_its_faces() {
    let mut mesh = grid(8);
    for position in mesh.positions_mut() {
        if position.x > 4.0 {
            position.y = (position.x * 3.0 + position.z * 5.0).sin();
        }
    }
    let result = apply(&to_ratio(0.9), &mesh);
    assert!(triangles(&result) < triangles(&mesh));
    let whole = result.faces().filter(|face| face.len() == 4).count();
    assert!(whole > 40, "{whole}");
}

#[test]
fn a_flat_part_becomes_one_face() {
    let planar = Decimate {
        method: Method::Planar,
        ..Decimate::default()
    };
    let result = apply(&planar, &grid(5));
    assert_eq!(result.count(Domain::Face), 1);
    assert_eq!(result.count(Domain::Vertex), 4);
    assert_eq!(apply(&planar, &cube()), cube());
}

#[test]
fn a_flat_face_does_not_go_around_a_curve() {
    let planar = Decimate {
        method: Method::Planar,
        angle: 0.2,
        ..Decimate::default()
    };
    let result = apply(&planar, &ball(48));
    assert_closed(&result);
    assert!(result.count(Domain::Face) < ball(48).count(Domain::Face) / 2);
    assert!((volume(&result) / volume(&ball(48)) - 1.0).abs() < 0.05);
}

#[test]
fn marked_edges_and_materials_stay() {
    let mut mesh = grid(4);
    mesh.set_materials(vec!["a".into(), "b".into()]);
    let topology = Topology::new(&mesh);
    let in_front = |face: u32| mesh.face_center(face).z < 2.0;
    let behind: Vec<_> = (0..16).map(|face| i32::from(!in_front(face))).collect();
    let seams: Vec<_> = (0..mesh.count(Domain::Edge) as u32)
        .map(|edge| {
            let mut ends = mesh.edges()[edge as usize].into_iter();
            topology.edge_corners(edge).len() == 2 && ends.all(|end| mesh.position(end).x == 2.0)
        })
        .collect();
    mesh.set_values(Domain::Face, names::MATERIAL, behind)
        .unwrap();
    mesh.set_values(Domain::Edge, names::SEAM, seams).unwrap();
    let planar = Decimate {
        method: Method::Planar,
        ..Decimate::default()
    };
    let result = apply(&planar, &mesh);
    assert_eq!(result.count(Domain::Face), 4);
    let seams = result.values::<bool>(Domain::Edge, names::SEAM).unwrap();
    assert_eq!(seams.iter().filter(|it| **it).count(), 2);
    let collapsed = apply(&to_ratio(0.3), &mesh);
    let seam = collapsed.values::<bool>(Domain::Edge, names::SEAM).unwrap();
    let mut seams = collapsed
        .edges()
        .iter()
        .zip(seam)
        .filter(|(_, is_seam)| **is_seam);
    assert!(collapsed.count(Domain::Face) >= 4);
    assert!(seams.clone().count() > 0);
    assert!(seams.all(|(ends, _)| {
        ends.iter()
            .all(|end| (collapsed.position(*end).x - 2.0).abs() < 1e-3)
    }));
}

#[test]
fn an_open_mesh_never_disappears() {
    let result = apply(&to_ratio(0.0), &grid(4));
    assert!(result.count(Domain::Face) > 0);
    let quad = to_ratio(0.5).apply(&grid(1), &Places::default());
    assert!(quad.is_err());
    let planar = Decimate {
        method: Method::Planar,
        ..Decimate::default()
    };
    assert_eq!(apply(&planar, &grid(1)), grid(1));
}

#[test]
fn faces_with_another_texture_stay_apart() {
    let mut mesh = grid(2);
    let far = |face: u32| mesh.face_center(face).x > 1.0;
    let islands: Vec<_> = (0..4)
        .map(|face| if far(face) { 10.0 } else { 0.0 })
        .collect();
    let faces: Vec<_> = mesh.faces().map(|face| face.indices()).collect();
    let uv = mesh.values_mut::<Vec2>(Domain::Corner, names::UV);
    for (corners, offset) in faces.into_iter().zip(islands) {
        for corner in corners {
            uv[corner as usize].x += offset;
        }
    }
    let planar = Decimate {
        method: Method::Planar,
        ..Decimate::default()
    };
    assert_eq!(apply(&planar, &mesh).count(Domain::Face), 2);
}

#[test]
fn faces_that_stay_are_drawn_along_the_same_diagonal() {
    const CHOSEN: [bool; 4] = [false, true, false, true];
    let mut ball = ball(16);
    let quads: Vec<_> = ball.faces().map(|face| face.indices()).collect();
    let marks = ball.values_mut::<bool>(Domain::Corner, names::DIAGONAL);
    for quad in quads.into_iter().filter(|quad| quad.len() == 4) {
        marks[quad.start as usize..quad.end as usize].copy_from_slice(&CHOSEN);
    }
    let result = apply(&to_ratio(0.8), &ball);
    let marks = result.values::<bool>(Domain::Corner, names::DIAGONAL);
    let marks = marks.unwrap();
    let mut kept = 0;
    for face in result.faces() {
        let marks = &marks[face.indices().start as usize..face.indices().end as usize];
        assert!(marks == CHOSEN || !marks.contains(&true));
        kept += usize::from(marks == CHOSEN);
    }
    assert!(kept > 20, "{kept}");
}
