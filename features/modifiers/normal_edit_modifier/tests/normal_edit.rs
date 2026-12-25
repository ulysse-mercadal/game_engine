//! What light sees on a mesh that has the modifier.

use edit_mesh_types::{EditMesh, Topology};
use engine_api::ecs::World;
use glam::{Affine3A, Vec3};
use mesh_testing::{cube, grid};
use modeling_types::{Modifier, Places};
use normal_edit_modifier::{EditNormals, Mixing, SeenShape};

/// The directions that light sees.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn seen(mesh: &EditMesh) -> Vec<Vec3> {
    mesh.corner_normals(&Topology::new(mesh))
}

#[test]
fn a_cube_is_seen_as_a_ball() {
    let round = EditNormals::default();
    let round = round.apply(&cube(), &Places::default()).unwrap();
    for (corner, normal) in (0..).zip(seen(&round)) {
        let outside = round.position(round.corner_vertex(corner)).normalize();
        assert!(normal.distance(outside) < 1e-5, "{normal} is not {outside}");
    }
}

#[test]
fn everything_looks_at_an_object() {
    let flat = EditNormals {
        shape: SeenShape::Flat,
        ..EditNormals::default()
    };
    assert!(flat.apply(&grid(3), &Places::default()).is_err());
    let object = World::default().spawn(()).unwrap();
    let far = Affine3A::from_translation(Vec3::new(101.5, 0.0, 1.5));
    let places = Places::default().with(object, far);
    let flat = EditNormals {
        object: Some(object),
        ..flat
    };
    let sideways = flat.apply(&grid(3), &places).unwrap();
    assert!(seen(&sideways).iter().all(|it| it.distance(Vec3::X) < 1e-5));
    let half = EditNormals {
        mixing: Mixing::Add,
        ..flat
    };
    let half = half.apply(&grid(3), &places).unwrap();
    let between = (Vec3::X + Vec3::Y).normalize();
    assert!(seen(&half).iter().all(|it| it.distance(between) < 1e-5));
}
