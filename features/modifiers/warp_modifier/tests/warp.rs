use engine_api::ecs::Entity;
use glam::{Affine3A, Vec3};
use mesh_testing::cube;
use mesh_tools_types::Fade;
use modeling_types::{Modifier, Places};
use warp_modifier::Warp;

/// Two objects.
fn objects() -> [Entity; 2] {
    [1, 2].map(|index| Entity::new(index, 0))
}

#[test]
fn vertices_follow_from_an_object_to_another() {
    let [from, to] = objects();
    let warp = Warp {
        from: Some(from),
        to: Some(to),
        radius: 1.5,
        fade: Fade::Constant,
        ..Warp::default()
    };
    let start = Affine3A::from_translation(Vec3::ONE);
    let end = Affine3A::from_translation(Vec3::new(1.0, 3.0, 1.0));
    let places = Places::default().with(from, start).with(to, end);
    let before = cube();
    let after = warp.apply(&before, &places).unwrap();
    for (old, new) in before.positions().iter().zip(after.positions()) {
        let is_near = *old == Vec3::ONE;
        assert_eq!(
            *new - *old,
            if is_near { Vec3::Y * 2.0 } else { Vec3::ZERO }
        );
    }
    assert!(warp.apply(&before, &Places::default()).is_err());
    assert_eq!(Warp::default().apply(&before, &places).unwrap(), before);
}

#[test]
fn a_flat_object_cannot_be_the_start() {
    let [from, to] = objects();
    let warp = Warp {
        from: Some(from),
        to: Some(to),
        ..Warp::default()
    };
    let flat = Affine3A::from_scale(Vec3::new(1.0, 0.0, 1.0));
    let places = Places::default().with(from, flat);
    let places = places.with(to, Affine3A::IDENTITY);
    assert!(warp.apply(&cube(), &places).is_err());
}
