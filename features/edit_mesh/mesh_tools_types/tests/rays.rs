use edit_mesh_types::{Domain, EditMesh, names};
use glam::Vec3;
use mesh_testing::{ball, cube, mesh};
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

/// A cube from -1 to 1, seen from places inside, on a side and past a corner.
#[test]
fn the_closest_place_is_on_the_surface() {
    let rays = MeshRays::new(&cube());
    let cases = [
        ([0.2, 3.0, -0.4], [0.2, 1.0, -0.4]),
        ([0.1, 0.0, 0.8], [0.1, 0.0, 1.0]),
        ([2.0, 0.3, 5.0], [1.0, 0.3, 1.0]),
        ([-4.0, -4.0, -4.0], [-1.0, -1.0, -1.0]),
    ];
    for (from, expected) in cases {
        let point = rays.nearest(from.into(), 100.0).unwrap();
        assert!(point.place.distance(expected.into()) < 1e-5, "{point:?}");
        assert!(point.mix(cube().positions()).distance(point.place) < 1e-5);
    }
    assert_eq!(rays.nearest(Vec3::splat(9.0), 1.0), None);
    let nothing = MeshRays::new(&EditMesh::default());
    assert_eq!(nothing.nearest(Vec3::ZERO, 1.0), None);
}

#[test]
fn the_closest_place_is_the_same_as_without_boxes() {
    let ball = ball(24);
    let rays = MeshRays::new(&ball);
    for step in 0..200 {
        let angle = step as f32 * 0.7;
        let from = Vec3::new(angle.cos(), angle.sin(), (angle * 1.7).cos()) * (0.5 + angle % 1.3);
        let point = rays.nearest(from, 100.0).unwrap();
        let faces = 0..ball.count(Domain::Face) as u32;
        let alone = faces.map(|face| {
            let face = ball.face(face);
            let points: Vec<_> = face
                .vertices()
                .map(|it| ball.position(it).to_array())
                .collect();
            let numbers: Vec<_> = (0..points.len() as u32).collect();
            let face = MeshRays::new(&mesh(&points, &[&numbers], &[]));
            face.nearest(from, 100.0).unwrap().place.distance(from)
        });
        let shortest = alone.fold(f32::MAX, f32::min);
        assert!(
            (point.place.distance(from) - shortest).abs() < 1e-5,
            "step {step}"
        );
    }
}
