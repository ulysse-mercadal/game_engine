use edit_mesh_types::{EditMesh, Weight, Weights};
use engine_api::ecs::Entity;
use glam::{Affine3A, Vec3};
use hook_modifier::Hook;
use mesh_testing::cube;
use modeling_types::{Modifier, Places};

const OBJECT: Entity = Entity::new(1, 0);

/// A cube whose vertices on the right are in a group.
fn grouped() -> EditMesh {
    let mut mesh = cube();
    let half = Weight {
        group: 0,
        value: 0.5,
    };
    let vertices = mesh.positions().iter();
    let vertices = vertices.map(|place| {
        if place.x > 0.0 {
            vec![half]
        } else {
            Vec::new()
        }
    });
    let weights = Weights::new(vec!["hook".to_owned()], vertices.collect()).unwrap();
    mesh.set_weights(weights).unwrap();
    mesh
}

#[test]
fn a_group_follows_an_object() {
    let hook = Hook {
        object: Some(OBJECT),
        rest: Some(Affine3A::from_translation(Vec3::X)),
        group: "hook".to_owned(),
        ..Hook::default()
    };
    let places = Places::default().with(OBJECT, Affine3A::from_translation(Vec3::X * 3.0));
    let mesh = grouped();
    let pulled = hook.apply(&mesh, &places).unwrap();
    for (old, new) in mesh.positions().iter().zip(pulled.positions()) {
        let expected = if old.x > 0.0 { *old + Vec3::X } else { *old };
        assert_eq!(*new, expected);
    }
    assert!(hook.apply(&mesh, &Places::default()).is_err());
    let free = Hook { rest: None, ..hook };
    assert_eq!(free.apply(&mesh, &places).unwrap(), mesh);
}

#[test]
fn a_radius_limits_the_hook() {
    let hook = Hook {
        object: Some(OBJECT),
        rest: Some(Affine3A::from_translation(Vec3::ONE)),
        radius: Some(1.0),
        ..Hook::default()
    };
    let places = Places::default().with(OBJECT, Affine3A::from_translation(Vec3::ONE * 2.0));
    let pulled = hook.apply(&cube(), &places).unwrap();
    let moved = pulled.positions().iter().zip(cube().positions().to_vec());
    let moved: Vec<_> = moved.filter(|(new, old)| **new != *old).collect();
    assert_eq!(moved.len(), 1);
    assert_eq!(*moved[0].0, Vec3::ONE * 2.0);
}
