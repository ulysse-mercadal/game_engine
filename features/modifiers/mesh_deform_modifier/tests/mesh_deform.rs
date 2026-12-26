use edit_mesh_types::EditMesh;
use engine_api::ecs::Entity;
use glam::{Affine3A, Quat, Vec3};
use mesh_deform_modifier::MeshDeform;
use mesh_testing::{ball, cube, mesh};
use modeling_types::{Modifier, Places};
use std::sync::Arc;

const CAGE: Entity = Entity::new(1, 0);

/// Deforms a small ball in a cube of two meters.
///
/// # Arguments
///
/// * `change` - Moves a corner of the cube.
fn deformed(change: impl Fn(Vec3) -> Vec3) -> [EditMesh; 2] {
    deformed_in(cube(), change)
}

/// Deforms a small ball in a cage.
///
/// # Arguments
///
/// * `cage` - The cage.
/// * `change` - Moves one of its vertices.
fn deformed_in(mut cage: EditMesh, change: impl Fn(Vec3) -> Vec3) -> [EditMesh; 2] {
    let mut small = ball(8);
    small
        .positions_mut()
        .iter_mut()
        .for_each(|place| *place *= 0.7);
    let deform = MeshDeform::bound(CAGE, cage.positions().to_vec());
    let corners = cage.positions_mut().iter_mut();
    corners.for_each(|corner| *corner = change(*corner));
    let places = Places::default().with(CAGE, Affine3A::IDENTITY);
    let result = deform.apply(&small, &places.with_mesh(CAGE, Arc::new(cage)));
    [small, result.unwrap()]
}

#[test]
fn the_mesh_follows_what_the_whole_cage_does() {
    let turn = Quat::from_rotation_z(0.7);
    let change = |place: Vec3| turn * place * Vec3::new(1.0, 2.0, 0.5) + Vec3::X;
    let [before, after] = deformed(change);
    for (old, new) in before.positions().iter().zip(after.positions()) {
        assert!(new.distance(change(*old)) < 2e-3, "{old} {new}");
    }
}

#[test]
fn a_corner_pulls_what_is_near() {
    let [before, after] = deformed(|place| {
        if place == Vec3::ONE {
            place * 2.0
        } else {
            place
        }
    });
    let moved = |near: Vec3| {
        let pairs = before.positions().iter().zip(after.positions());
        let closest = pairs.min_by(|a, b| a.0.distance(near).total_cmp(&b.0.distance(near)));
        let (old, new) = closest.unwrap();
        old.distance(*new)
    };
    assert!(moved(Vec3::ONE) > 0.15, "{}", moved(Vec3::ONE));
    assert!(moved(Vec3::NEG_ONE) < 0.1, "{}", moved(Vec3::NEG_ONE));
}

#[test]
fn a_cage_with_other_vertices_has_to_be_bound_again() {
    let places = Places::default().with(CAGE, Affine3A::IDENTITY);
    let places = places.with_mesh(CAGE, Arc::new(ball(4)));
    let deform = MeshDeform::bound(CAGE, cube().positions().to_vec());
    assert!(deform.apply(&ball(8), &places).is_err());
    let free = MeshDeform::bound(CAGE, Vec::new());
    assert_eq!(free.apply(&ball(8), &places).unwrap(), ball(8));
}

#[test]
fn vertices_on_the_cage_stay_on_it() {
    let cage = cube();
    let deform = MeshDeform::bound(CAGE, cage.positions().to_vec());
    let mut wide = cage.clone();
    wide.positions_mut()
        .iter_mut()
        .for_each(|place| place.x *= 3.0);
    let places = Places::default().with(CAGE, Affine3A::IDENTITY);
    let places = places.with_mesh(CAGE, Arc::new(wide));
    let points = [
        [1.0, 1.0, 1.0],
        [1.0, 0.25, -0.5],
        [1.0, 0.0, 1.0],
        [0.0, 0.0, 0.0],
    ];
    let result = deform.apply(&mesh(&points, &[], &[]), &places).unwrap();
    for (old, new) in points.iter().zip(result.positions()) {
        let expected = Vec3::from(*old) * Vec3::new(3.0, 1.0, 1.0);
        assert!(new.distance(expected) < 1e-3, "{new} {expected}");
    }
}

#[test]
fn a_cage_with_many_vertices_is_followed_as_well() {
    let change = |place: Vec3| place * Vec3::new(1.0, 2.0, 0.5) + Vec3::X;
    let [before, after] = deformed_in(ball(64), change);
    for (old, new) in before.positions().iter().zip(after.positions()) {
        assert!(new.distance(change(*old)) < 5e-3, "{old} {new}");
    }
}

#[test]
fn other_faces_on_the_same_vertices_are_followed() {
    let square = cube();
    let points: Vec<_> = square.positions().iter().map(|it| it.to_array()).collect();
    let faces = square.faces().flat_map(|face| {
        let corners: Vec<_> = face.vertices().collect();
        [[0, 1, 2], [0, 2, 3]].map(|triangle| triangle.map(|corner| corners[corner]))
    });
    let faces: Vec<_> = faces.collect();
    let faces: Vec<&[u32]> = faces.iter().map(|face| &face[..]).collect();
    let triangles = mesh(&points, &faces, &[]);
    let deform = MeshDeform::bound(CAGE, square.positions().to_vec());
    let small = mesh(&[[0.5, 0.2, 0.1]], &[], &[]);
    for cage in [&triangles, &square, &triangles] {
        let places = Places::default().with(CAGE, Affine3A::IDENTITY);
        let places = places.with_mesh(CAGE, Arc::new(cage.clone()));
        let end = deform.apply(&small, &places).unwrap().position(0);
        assert!(end.distance(small.position(0)) < 2e-3, "{end}");
    }
}

#[test]
fn a_cage_with_too_many_vertices_is_refused() {
    let cage = ball(50);
    let deform = MeshDeform::bound(CAGE, cage.positions().to_vec());
    let places = Places::default().with(CAGE, Affine3A::IDENTITY);
    let places = places.with_mesh(CAGE, Arc::new(cage));
    assert!(deform.apply(&ball(100), &places).is_err());
}
