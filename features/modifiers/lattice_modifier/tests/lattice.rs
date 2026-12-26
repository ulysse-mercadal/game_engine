use edit_mesh_types::EditMesh;
use engine_api::ecs::Entity;
use glam::{Affine3A, Vec3};
use lattice_modifier::{Curve, Lattice, MakeCage, cage_size};
use mesh_testing::{cube, grid};
use modeling_types::{Modifier, Operation, Places};
use std::sync::Arc;

const CAGE: Entity = Entity::new(1, 0);

/// A straight cage.
fn cage() -> EditMesh {
    MakeCage::default().apply(&EditMesh::default()).unwrap()
}

/// A cube of two meters in a cage as large as it.
///
/// # Arguments
///
/// * `curve` - How the mesh follows the points.
/// * `change` - Moves a point of the cage.
fn deformed(curve: Curve, change: impl Fn(Vec3) -> Vec3) -> EditMesh {
    let mut cage = cage();
    let points = cage.positions_mut().iter_mut();
    points.for_each(|point| *point = change(*point));
    let lattice = Lattice {
        cage: Some(CAGE),
        curve,
        ..Lattice::default()
    };
    let places = Places::default().with(CAGE, Affine3A::from_scale(Vec3::splat(2.0)));
    lattice
        .apply(&cube(), &places.with_mesh(CAGE, Arc::new(cage)))
        .unwrap()
}

#[test]
fn a_cage_knows_its_size() {
    let make = MakeCage {
        columns: 2,
        rows: 4,
        layers: 5,
    };
    let mesh = make.apply(&cage()).unwrap();
    assert_eq!(cage_size(&mesh), Some([2, 4, 5]));
    assert_eq!(cage_size(&cage()), Some([3, 3, 3]));
    assert_eq!(cage_size(&grid(3)), None);
    assert!(make.apply(&cube()).is_err());
    let small = MakeCage {
        columns: 0,
        rows: 2,
        layers: 2,
    };
    assert_eq!(cage_size(&small.apply(&cage()).unwrap()), Some([2, 2, 2]));
}

#[test]
fn the_mesh_follows_the_whole_cage() {
    for curve in [Curve::Soft, Curve::Precise, Curve::Straight] {
        assert_eq!(deformed(curve, |point| point), cube());
        let moved = deformed(curve, |point| point + Vec3::Y);
        for (old, new) in cube().positions().iter().zip(moved.positions()) {
            assert!(new.distance(*old + Vec3::Y * 2.0) < 1e-5, "{curve:?} {new}");
        }
    }
}

#[test]
fn a_corner_follows_its_point() {
    let lift = |point: Vec3| {
        if point == Vec3::splat(0.5) {
            point * 2.0
        } else {
            point
        }
    };
    for (curve, height) in [
        (Curve::Straight, 2.0),
        (Curve::Precise, 2.0),
        (Curve::Soft, 1.6),
    ] {
        let moved = deformed(curve, lift);
        let highest = moved.positions().iter().map(|it| it.y).fold(0.0, f32::max);
        assert!(
            highest > 1.2 && highest <= height + 1e-5,
            "{curve:?} {highest}"
        );
    }
}

#[test]
fn only_a_cage_can_be_followed() {
    let lattice = Lattice {
        cage: Some(CAGE),
        ..Lattice::default()
    };
    let places = Places::default().with(CAGE, Affine3A::IDENTITY);
    let wrong = places.clone().with_mesh(CAGE, Arc::new(cube()));
    assert!(lattice.apply(&cube(), &wrong).is_err());
    assert!(lattice.apply(&cube(), &places).is_err());
}
