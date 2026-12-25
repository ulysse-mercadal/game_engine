//! What light sees on a mesh with round edges.

use edit_mesh_types::{Domain, EditMesh, Topology, names};
use mesh_testing::cube;
use mesh_tools_types::{Bevel, BevelTarget, FaceStrength, FaceWeight, bevel};
use modeling_types::{Modifier, Places};
use weighted_normals_modifier::WeighNormals;

/// A cube with small faces along its edges, and light that goes smoothly everywhere.
fn round_cube() -> EditMesh {
    let small = Bevel {
        target: BevelTarget::Edges,
        width: 0.1,
        segments: 1,
        profile: 0.5,
        is_clamped: true,
    };
    let mut round = bevel(&cube(), &small, |_| 1.0).unwrap().mesh;
    round
        .values_mut::<bool>(Domain::Face, names::SMOOTH)
        .fill(true);
    round
}

/// How far light is from the direction of the six large faces, at worst.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn worst(mesh: &EditMesh) -> f32 {
    let topology = Topology::new(mesh);
    let normals = mesh.corner_normals(&topology);
    let corners = 0..mesh.count(Domain::Corner) as u32;
    let large = corners.filter_map(|corner| {
        let face = topology.corner_face(corner);
        let is_large = mesh.face_area_normal(face).length() > 2.0;
        is_large.then(|| normals[corner as usize].angle_between(mesh.face_normal(face)))
    });
    large.fold(0.0, f32::max)
}

#[test]
fn large_faces_look_flat() {
    let round = round_cube();
    assert!(worst(&round) > 0.3);
    let light = |modifier: WeighNormals| {
        let changed = modifier.apply(&round, &Places::default()).unwrap();
        assert_eq!(changed.positions(), round.positions());
        worst(&changed)
    };
    assert!(light(WeighNormals::default()) < 0.1);
    let sure = WeighNormals {
        ratio: 1000.0,
        ..WeighNormals::default()
    };
    assert!(light(sure) < 0.001);
    let by_angle = WeighNormals {
        by: FaceWeight::Angle,
        ratio: 0.01,
        ..WeighNormals::default()
    };
    assert!(light(by_angle) > 0.2);
}

#[test]
fn a_strong_face_decides_alone() {
    let mut round = round_cube();
    let topology = Topology::new(&round);
    let faces = 0..round.count(Domain::Face) as u32;
    let large = faces.filter(|face| round.face_area_normal(*face).length() > 2.0);
    let large: Vec<_> = large.collect();
    let strengths = round.values_mut::<i32>(Domain::Face, names::STRENGTH);
    for face in large {
        strengths[face as usize] = FaceStrength::Strong.number();
    }
    let modifier = WeighNormals {
        by: FaceWeight::Angle,
        uses_strength: true,
        ..WeighNormals::default()
    };
    let changed = modifier.apply(&round, &Places::default()).unwrap();
    assert!(worst(&changed) < 0.001);
    assert_eq!(
        changed.corner_normals(&topology).len(),
        round.count(Domain::Corner)
    );
}
