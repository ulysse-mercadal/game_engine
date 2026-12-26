//! What is found in simple shapes.

use edit_mesh_types::{Domain, EditMesh};
use glam::{Affine3A, EulerRot, Quat, Vec3};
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
    let findings = check.find(mesh).unwrap();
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
    let findings = Overhangs::default().find(&ball).unwrap();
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

/// A mesh turned in many ways, which rounds its numbers differently each time.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn turned(mesh: &EditMesh) -> impl Iterator<Item = EditMesh> {
    (0..60).map(|step| {
        let [x, y, z] = [0.37, 1.13, 2.71].map(|speed| speed * step as f32);
        let turn = Quat::from_euler(EulerRot::XYZ, x, y, z);
        mesh.placed(Affine3A::from_quat(turn))
    })
}

/// A mesh whose faces look at the other side.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn flipped(mesh: &EditMesh) -> EditMesh {
    let faces = mesh.faces().map(|face| face.vertices().rev().collect());
    let faces: Vec<Vec<u32>> = faces.collect();
    EditMesh::new(mesh.positions().to_vec(), &faces, &[]).unwrap()
}

#[test]
fn a_flat_face_with_a_straight_corner_is_not_bent() {
    let points = [
        [0.0; 3],
        [0.0, 0.0, 0.3],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
    ];
    let square = mesh(&points, &[&[0, 1, 2, 3, 4]], &[]);
    let crossed = mesh(&points, &[&[0, 2, 4, 3]], &[]);
    for (square, crossed) in turned(&square).zip(turned(&crossed)) {
        assert!(found(&BentFaces::default(), &square).is_empty());
        assert_eq!(found(&BentFaces::default(), &crossed), [0]);
    }
}

#[test]
fn faces_that_only_touch_do_not_cross() {
    let small = Affine3A::from_scale(Vec3::splat(0.5));
    let on_top = Affine3A::from_translation(Vec3::Y * 1.5) * small;
    let places = [
        Affine3A::from_translation(Vec3::Y * 2.0),
        Affine3A::from_translation(Vec3::new(0.3, 2.0, 0.2)),
        on_top,
    ];
    for place in places {
        for touching in turned(&cube().joined(&cube(), place)) {
            assert!(found(&Crossings, &touching).is_empty());
        }
    }
}

/// A pole that is much longer than the plate it goes through is thick.
#[test]
fn both_sides_of_a_thin_plate_are_crossed() {
    let plate = cube().placed(Affine3A::from_scale(Vec3::new(1.0, 0.0025, 1.0)));
    let pole = Affine3A::from_scale(Vec3::new(0.1, 50.0, 0.1));
    let crossing = found(&Crossings, &plate.joined(&cube(), pole));
    let sides = crossing.iter().filter(|face| **face < 6);
    assert_eq!(sides.count(), 2);
}

#[test]
fn a_chamfer_at_the_limit_does_not_hang() {
    let points = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [1.0, 1.0, 1.0],
        [0.0, 1.0, 1.0],
    ];
    let slope = mesh(&points, &[&[0, 1, 2, 3]], &[]);
    for step in 0..60 {
        let slope = slope.placed(Affine3A::from_rotation_y(step as f32 * 0.37));
        assert!(found(&Overhangs::default(), &slope).is_empty());
    }
}

/// The faces of a flat sheet are not a fold when one of them looks at the other side.
#[test]
fn a_turned_face_is_not_a_fold() {
    let points = [[0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]];
    let sheet = mesh(&points, &[&[0, 1, 2], &[0, 1, 3]], &[]);
    assert!(found(&SharpEdges::default(), &sheet).is_empty());
}

#[test]
fn a_large_shell_is_thin_everywhere() {
    let shell = |radius| ball(24).placed(Affine3A::from_scale(Vec3::splat(radius)));
    let inside = flipped(&shell(49.99));
    let shell = shell(50.0).joined(&inside, Affine3A::IDENTITY);
    let thin = found(&ThinWalls { thickness: 0.02 }, &shell);
    assert_eq!(thin.len(), shell.count(Domain::Face));
}

/// The angles of a cube are at the limit, however it is turned.
#[test]
fn an_angle_at_the_limit_is_not_past_it() {
    for cube in turned(&cube()) {
        assert!(found(&SharpEdges { angle: 90.0 }, &cube).is_empty());
        assert!(found(&SharpEdges { angle: 180.0 }, &cube).is_empty());
        for angle in [0.0, 90.0, 180.0] {
            assert!(found(&BentFaces { angle }, &cube).is_empty());
        }
    }
}

/// A single face around the hollow looks at the matter.
#[test]
fn a_face_that_does_not_look_at_its_hollow_is_found() {
    let hollow = flipped(&cube());
    let faces = (0..).zip(hollow.faces()).map(|(face, corners)| {
        let vertices: Vec<_> = corners.vertices().collect();
        match face == 2 {
            true => vertices.into_iter().rev().collect(),
            false => vertices,
        }
    });
    let faces: Vec<Vec<u32>> = faces.collect();
    let hollow = EditMesh::new(hollow.positions().to_vec(), &faces, &[]).unwrap();
    let mesh = cube().joined(&hollow, Affine3A::from_scale(Vec3::splat(0.5)));
    for mesh in turned(&mesh) {
        assert_eq!(found(&InwardFaces, &mesh), [8]);
    }
}

/// A cube with a hollow is right, whether it is turned or not.
#[test]
fn the_faces_around_a_hollow_look_at_it() {
    let small = Affine3A::from_scale(Vec3::splat(0.5));
    let hollow = cube().joined(&flipped(&cube()), small);
    for hollow in turned(&hollow) {
        assert!(found(&InwardFaces, &hollow).is_empty());
    }
    assert_eq!(found(&InwardFaces, &flipped(&cube())).len(), 6);
}

#[test]
fn weights_are_those_of_the_group() {
    let mut mesh = cube();
    let weights = GroupWeights::default();
    assert!(weights.find(&mesh).is_err());
    let values = (0..8).map(|vertex| (vertex == 3).then_some(0.5));
    mesh.set_weights(mesh.weights().with_group("Leg", values))
        .unwrap();
    let findings = weights.find(&mesh).unwrap();
    assert_eq!(findings.domain, Domain::Vertex);
    assert_eq!(findings.found().collect::<Vec<_>>(), [3]);
    assert_eq!(findings.values[3], 0.5);
    let group = "Arm".to_owned();
    assert!(GroupWeights { group }.find(&mesh).is_err());
}
