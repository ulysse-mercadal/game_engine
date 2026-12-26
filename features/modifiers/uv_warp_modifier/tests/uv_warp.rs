use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::Entity;
use glam::{Affine3A, Vec2, Vec3};
use mesh_testing::{grid, mesh};
use modeling_types::{Modifier, Places};
use std::f32::consts::FRAC_PI_2;
use uv_warp_modifier::UvWarp;

/// A sheet with a whole image on it.
fn sheet() -> EditMesh {
    let mut sheet = grid(2);
    let vertices = sheet.corner_vertices();
    let places = vertices.iter().map(|it| sheet.position(*it) / 2.0);
    let places: Vec<_> = places.map(|place| Vec2::new(place.x, place.z)).collect();
    let uvs = sheet.values_mut::<Vec2>(Domain::Corner, names::UV);
    uvs.copy_from_slice(&places);
    sheet
}

/// Checks where the coordinates go.
///
/// # Arguments
///
/// * `warp` - The settings.
/// * `places` - Where the other objects are.
/// * `expected` - The new coordinates, from the old ones.
fn check(warp: &UvWarp, places: &Places, expected: impl Fn(Vec2) -> Vec2) {
    let sheet = sheet();
    let warped = warp.apply(&sheet, places).unwrap();
    let [old, new] = [&sheet, &warped].map(|it| it.values::<Vec2>(Domain::Corner, names::UV));
    for (old, new) in old.unwrap().iter().zip(new.unwrap()) {
        assert!(new.distance(expected(*old)) < 1e-5, "{old} {new}");
    }
}

#[test]
fn an_image_turns_and_grows_around_its_center() {
    let nothing = Places::default();
    check(&UvWarp::default(), &nothing, |uv| uv);
    let warp = UvWarp {
        offset: Vec2::new(0.25, 0.0),
        scale: Vec2::new(2.0, 1.0),
        ..UvWarp::default()
    };
    check(&warp, &nothing, |uv| {
        Vec2::new((uv.x - 0.5) * 2.0 + 0.75, uv.y)
    });
    let turned = UvWarp {
        angle: FRAC_PI_2,
        ..UvWarp::default()
    };
    check(&turned, &nothing, |uv| Vec2::new(uv.y, 1.0 - uv.x));
}

#[test]
fn an_image_follows_an_object_from_another_one() {
    let [from, to] = [Entity::new(1, 0), Entity::new(2, 0)];
    let warp = UvWarp {
        from: Some(from),
        to: Some(to),
        ..UvWarp::default()
    };
    let places = Places::default().with(to, Affine3A::from_translation(Vec3::X));
    let places = places.with(from, Affine3A::from_translation(Vec3::new(1.5, 0.25, 0.0)));
    check(&warp, &places, |uv| uv + Vec2::new(0.5, -0.25));
    check(&warp, &Places::default(), |uv| uv);
}

#[test]
fn a_mesh_without_an_image_stays() {
    let warp = UvWarp {
        offset: Vec2::ONE,
        ..UvWarp::default()
    };
    let bare = mesh(&[[0.0; 3], [1.0; 3]], &[], &[[0, 1]]);
    assert_eq!(warp.apply(&bare, &Places::default()).unwrap(), bare);
}
