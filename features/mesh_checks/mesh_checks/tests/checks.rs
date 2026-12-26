//! What is found in simple shapes.

use edit_mesh_types::{Domain, EditMesh};
use glam::{Affine3A, Vec3};
use mesh_checks::{
    BentFaces, Crossings, GroupWeights, InwardFaces, Overhangs, SharpEdges, ThinWalls,
};
use mesh_testing::{ball, cube, edge, grid, mesh};
use modeling_types::MeshCheck;

/// The faces or the edges that are found.
///
/// # Arguments
///
/// * `check` - What to look for.
/// * `mesh` - Where.
fn found(check: &impl MeshCheck, mesh: &EditMesh) -> Vec<u32> {
    let findings = check.find(mesh);
    assert!(findings.is_for(mesh));
    assert!(
        findings
            .values
            .iter()
            .all(|value| (0.0..=1.0).contains(value))
    );
    findings.found().collect()
}

#[test]
fn only_what_looks_down_hangs() {
    let cube = cube();
    let hanging = found(&Overhangs::default(), &cube);
    assert_eq!(hanging.len(), 1);
    assert!(cube.face_normal(hanging[0]).abs_diff_eq(Vec3::NEG_Y, 1e-5));
    let ball = ball(16);
    let findings = Overhangs::default().find(&ball);
    for (face, value) in (0..).zip(&findings.values) {
        let looks_down = ball.face_normal(face).y < -(45.0_f32.to_radians().cos());
        assert_eq!(*value > 0.0, looks_down);
    }
    assert!(found(&Overhangs::default(), &EditMesh::default()).is_empty());
}

/// A cube that is flattened is only thin from above and below.
#[test]
fn thin_walls_are_found_from_both_sides() {
    let wall = cube().placed(Affine3A::from_scale(Vec3::new(1.0, 0.05, 1.0)));
    let thin = |thickness| found(&ThinWalls { thickness }, &wall);
    assert!(thin(0.01).is_empty());
    let sides = thin(0.2);
    assert_eq!(sides.len(), 2);
    assert!(
        sides
            .iter()
            .all(|face| wall.face_normal(*face).y.abs() > 0.99)
    );
}

#[test]
fn faces_that_cross_are_found_on_both_sides() {
    assert!(found(&Crossings, &cube()).is_empty());
    assert!(found(&Crossings, &grid(3)).is_empty());
    let apart = Affine3A::from_translation(Vec3::splat(5.0));
    let through = Affine3A::from_translation(Vec3::new(0.3, 0.4, 0.2));
    let two = |place| cube().joined(&cube(), place);
    assert!(found(&Crossings, &two(apart)).is_empty());
    let crossing = found(&Crossings, &two(through));
    assert!(crossing.iter().any(|face| *face < 6) && crossing.iter().any(|face| *face >= 6));
}

#[test]
fn a_face_with_a_raised_corner_is_bent() {
    let square = |height| {
        let points = [
            [0.0; 3],
            [0.0, 0.0, 1.0],
            [1.0, height, 1.0],
            [1.0, 0.0, 0.0],
        ];
        mesh(&points, &[&[0, 1, 2, 3]], &[])
    };
    assert!(found(&BentFaces::default(), &square(0.0)).is_empty());
    assert_eq!(found(&BentFaces::default(), &square(0.5)), [0]);
}

/// A sheet that is folded back is sharp, but not the corner of a cube.
#[test]
fn only_folds_are_sharp() {
    assert!(found(&SharpEdges::default(), &cube()).is_empty());
    let points = [[0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 0.1, 0.0]];
    let fold = mesh(&points, &[&[0, 1, 2], &[1, 0, 3]], &[]);
    assert_eq!(found(&SharpEdges::default(), &fold), [edge(&fold, 0, 1)]);
}

#[test]
fn a_face_that_looks_inside_is_found() {
    assert!(found(&InwardFaces, &cube()).is_empty());
    let cube = cube();
    let faces = (0..).zip(cube.faces()).map(|(face, corners)| {
        let vertices: Vec<_> = corners.vertices().collect();
        match face == 2 {
            true => vertices.into_iter().rev().collect(),
            false => vertices,
        }
    });
    let faces: Vec<Vec<u32>> = faces.collect();
    let turned = EditMesh::new(cube.positions().to_vec(), &faces, &[]).unwrap();
    assert_eq!(found(&InwardFaces, &turned), [2]);
}

#[test]
fn weights_are_those_of_the_group() {
    let mesh = cube();
    let findings = GroupWeights::default().find(&mesh);
    assert_eq!(findings.domain, Domain::Vertex);
    assert_eq!(findings.values, [0.0; 8]);
}
