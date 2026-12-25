use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use mesh_testing::cube;
use mesh_tools_types::MeshRays;

/// A sheet of squares of one meter, in the plane of X and Z, that goes up and down.
///
/// # Arguments
///
/// * `side` - How many squares it has along each side.
fn sheet(side: u32) -> EditMesh {
    let place = |x: u32, z: u32| Vec3::new(x as f32, ((x * 7 + z * 3) % 5) as f32 * 0.1, z as f32);
    let rows = (0..=side).flat_map(|z| (0..=side).map(move |x| place(x, z)));
    let start = |x, z| z * (side + 1) + x;
    let faces = (0..side).flat_map(|z| (0..side).map(move |x| (x, z)));
    let faces = faces.map(|(x, z)| {
        let below = start(x, z + 1);
        vec![start(x, z), below, below + 1, start(x, z) + 1]
    });
    EditMesh::new(rows.collect(), &faces.collect::<Vec<_>>(), &[]).unwrap()
}

#[test]
fn every_face_is_found_from_above() {
    let rays = MeshRays::new(&sheet(12));
    for face in 0..144 {
        let center = Vec3::new((face % 12) as f32 + 0.5, 3.0, (face / 12) as f32 + 0.5);
        let hit = rays.hit(center, Vec3::NEG_Y, 0.0..f32::INFINITY).unwrap();
        assert_eq!(hit.face, face);
        assert!(hit.distance > 2.5 && hit.distance <= 3.0);
        assert_eq!(rays.hit(center, Vec3::NEG_Y, 0.0..2.0), None);
        assert_eq!(rays.hit(center, Vec3::Y, 0.0..f32::INFINITY), None);
    }
}

/// What the user hid is not in the way.
#[test]
fn the_closest_face_hides_the_others() {
    let mut cube = cube();
    let hit = |mesh: &EditMesh, start| {
        let from = Vec3::new(0.1, 0.2, 5.0);
        MeshRays::new(mesh).hit(from, Vec3::NEG_Z, start..f32::INFINITY)
    };
    let first = hit(&cube, 0.0).unwrap();
    assert!((first.distance - 4.0).abs() < 1e-5);
    assert_eq!(cube.face_normal(first.face), Vec3::Z);
    let behind = hit(&cube, 5.0).unwrap();
    cube.values_mut::<bool>(Domain::Face, names::HIDDEN)[first.face as usize] = true;
    assert_eq!(hit(&cube, 0.0), Some(behind));
}

#[test]
fn an_empty_mesh_stops_nothing() {
    let rays = MeshRays::new(&EditMesh::default());
    assert_eq!(rays.hit(Vec3::ZERO, Vec3::X, 0.0..f32::INFINITY), None);
}
