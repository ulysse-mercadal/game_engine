use edit_mesh_types::EditMesh;
use glam::camera::rh::view::look_to_affine3;
use glam::{Affine3A, Mat3, Vec2, Vec3};
use mesh_testing::grid;
use sculpt_types::{
    DabPlace, Footprint, Laying, Paint, PenUse, Reach, SculptBrush, SculptCamera, SculptPlane,
    SculptStroke, SculptSurface, SculptSymmetry, SculptTexture, TextureLook,
};
use std::collections::BTreeSet;
use std::f32::consts::FRAC_PI_2;
use std::sync::Arc;

/// How many squares the surface has on each side of its middle.
const HALF: i32 = 10;

/// Raises the surface as much everywhere, or where the texture says.
const RAISE: SculptBrush = SculptBrush {
    effect: |sample, dab| sample.relief.unwrap_or(dab.normal),
    mark: None,
    reads_groups: false,
    slides: false,
    reach: Reach::Below,
    footprint: Footprint::Ball,
    grip: None,
    cloth: None,
    passes: 1,
    hardness: 1.0,
    smoothing: 0.0,
    is_front_only: false,
    plane: SculptPlane::USUAL,
    own: [0.0; 2],
    reads_start: false,
    builds_up: true,
    paint: Paint::WHITE,
    pen: PenUse {
        strength: false,
        radius: false,
        smoothing: false,
        hardness: false,
    },
    falloff: |_| 1.0,
    strength: 1.0,
    share: 1.0,
    symmetry: SculptSymmetry::NONE,
};

/// The eye of the user, above the surface. X is on its right.
///
/// # Arguments
///
/// * `place` - Where it is.
fn above(place: Vec3) -> SculptCamera {
    SculptCamera {
        to_eye: look_to_affine3(place, Vec3::NEG_Y, Vec3::NEG_Z).into(),
        is_flat: false,
    }
}

/// Flat squares around the origin, facing up.
fn flat() -> EditMesh {
    let mut mesh = grid(HALF as u32 * 2);
    let middle = Vec3::new(HALF as f32, 0.0, HALF as f32);
    for position in mesh.positions_mut() {
        *position -= middle;
    }
    mesh
}

/// An image that is only light in one part.
///
/// # Arguments
///
/// * `look` - How it is laid.
/// * `is_light` - Tells it from a place of the image, from its bottom left.
fn image(look: TextureLook, is_light: fn(Vec2) -> bool) -> SculptTexture {
    SculptTexture {
        pattern: Arc::new(move |place| Vec3::splat(f32::from(u8::from(is_light(place))))),
        look,
        camera: Some(above(Vec3::Y * 20.0)),
        meters: Vec3::ONE,
        seed: 0,
    }
}

/// A look that is the usual one, but for how it is laid.
///
/// # Arguments
///
/// * `laying` - How it is laid.
fn laid(laying: Laying) -> TextureLook {
    TextureLook {
        laying,
        ..TextureLook::default()
    }
}

/// A brush that the user sees from above.
///
/// # Arguments
///
/// * `across` - Where it is to the right.
/// * `radius` - Its size.
fn at(across: f32, radius: f32) -> DabPlace {
    DabPlace {
        center: Vec3::new(across, 0.0, 0.0),
        radius,
        view: Vec3::Y,
        ..DabPlace::default()
    }
}

/// The places of the vertices that moved, from the right then from the front.
///
/// # Arguments
///
/// * `brush` - The brush.
/// * `texture` - Its image.
/// * `places` - Where it is each time.
fn moved(brush: SculptBrush, texture: SculptTexture, places: &[DabPlace]) -> BTreeSet<[i32; 2]> {
    let mesh = flat();
    let mut surface = SculptSurface::new(&mesh);
    let mut stroke = SculptStroke::new(brush).with_texture(Some(texture));
    for place in places {
        stroke.touch(&mut surface, *place);
    }
    let all = mesh.positions().iter().zip(surface.mesh().positions());
    let moved = all.filter(|(from, to)| from.distance(**to) > 1e-4);
    moved
        .map(|(from, _)| [from.x.round() as i32, from.z.round() as i32])
        .collect()
}

/// Whether places are there, and are all as expected.
///
/// # Arguments
///
/// * `places` - The places.
/// * `is_expected` - Tells it from how far a place is to the right and to the front.
fn are_all(places: &BTreeSet<[i32; 2]>, is_expected: fn(i32, i32) -> bool) -> bool {
    !places.is_empty() && places.iter().all(|[x, z]| is_expected(*x, *z))
}

#[test]
fn the_dark_part_of_an_image_does_nothing() {
    let texture = image(laid(Laying::View), |place| place.x > 0.51);
    assert!(are_all(&moved(RAISE, texture, &[at(0.0, 4.0)]), |x, _| x > 0));
    let texture = image(laid(Laying::View), |place| place.y > 0.51);
    assert!(are_all(&moved(RAISE, texture, &[at(0.0, 4.0)]), |_, z| z < 0));
}

#[test]
fn an_image_turns_counterclockwise() {
    let look = TextureLook {
        angle: 90.0,
        ..laid(Laying::Surface)
    };
    let texture = image(look, |place| place.x > 0.51);
    assert!(are_all(&moved(RAISE, texture, &[at(0.0, 4.0)]), |_, z| z < 0));
}

#[test]
fn an_image_looks_the_same_on_an_object_that_is_drawn_as_in_a_mirror() {
    let mut texture = image(laid(Laying::View), |place| place.x > 0.51);
    let camera = texture.camera.as_mut().unwrap();
    camera.to_eye *= Affine3A::from_scale(Vec3::new(-1.0, 1.0, 1.0));
    assert!(are_all(&moved(RAISE, texture, &[at(0.0, 4.0)]), |x, _| x < 0));
}

#[test]
fn the_other_side_of_a_symmetry_has_the_image_as_in_a_mirror() {
    let brush = SculptBrush {
        symmetry: SculptSymmetry {
            mirror: [true, false, false],
            ..SculptSymmetry::NONE
        },
        ..RAISE
    };
    let texture = image(laid(Laying::View), |place| place.x > 0.51 && place.y > 0.51);
    let places = moved(brush, texture, &[at(5.0, 4.0)]);
    assert!(are_all(&places, |x, z| x.abs() > 5 && z < 0));
    assert!(places.iter().all(|[x, z]| places.contains(&[-x, *z])));
}

#[test]
fn an_image_can_stay_on_the_screen_or_on_the_object_while_the_brush_moves() {
    let places = [at(-1.0, 4.0), at(1.0, 4.0)];
    let on_screen = image(laid(Laying::Screen), |place| place.x > 0.51);
    assert!(are_all(&moved(RAISE, on_screen, &places), |x, _| x > 0));
    let on_object = image(laid(Laying::Object), |place| place.x > 0.01);
    let light = SculptBrush {
        effect: |_, dab| dab.normal * 0.01,
        ..RAISE
    };
    assert!(are_all(&moved(light, on_object, &places), |x, _| x > 0));
    let on_brush = image(laid(Laying::View), |place| place.x > 0.51);
    let moved = moved(RAISE, on_brush, &places);
    assert!(moved.contains(&[0, 0]));
}

#[test]
fn an_image_is_as_large_as_asked() {
    let wide = |size: f32| {
        let look = TextureLook {
            size: Vec3::splat(size),
            ..laid(Laying::View)
        };
        let texture = image(look, |place| (place - 0.5).abs().max_element() < 0.26);
        moved(RAISE, texture, &[at(0.0, 8.0)]).len()
    };
    assert_eq!(wide(1.0), 81);
    assert_eq!(wide(0.5), 25);
}

#[test]
fn an_image_can_follow_the_stroke() {
    let look = TextureLook {
        follows: true,
        ..laid(Laying::View)
    };
    let texture = image(look, |place| place.y > 0.51);
    let next = DabPlace {
        motion: Vec3::X,
        ..at(1.0, 4.0)
    };
    let places = moved(RAISE, texture.clone(), &[at(0.0, 4.0), next]);
    assert!(are_all(&places, |x, _| x > 0));
    let mut surface = SculptSurface::new(&flat());
    let mut stroke = SculptStroke::new(RAISE).with_texture(Some(texture));
    assert!(stroke.touch(&mut surface, at(0.0, 4.0)).is_empty());
    assert!(!stroke.end(&mut surface).is_empty());
    assert!(stroke.end(&mut surface).is_empty());
}

#[test]
fn an_image_keeps_its_size_on_the_screen_when_the_surface_goes_away() {
    let look = laid(Laying::Screen);
    let mut texture = image(look, |place| place.x > 0.76);
    texture.camera = Some(SculptCamera {
        to_eye: look_to_affine3(Vec3::X * 20.0, Vec3::new(-1.0, -0.5, 0.0), Vec3::Y).into(),
        is_flat: false,
    });
    let close = DabPlace {
        center: Vec3::X * 5.0,
        ..at(0.0, 6.0)
    };
    let start = moved(RAISE, texture.clone(), &[close]);
    let light = SculptBrush {
        effect: |_, dab| dab.normal * 0.01,
        ..RAISE
    };
    let further = moved(light, texture, &[close, at(-4.0, 6.0)]);
    let is_known =
        |place: &&[i32; 2]| Vec2::new(place[0] as f32 - 5.0, place[1] as f32).length() < 6.0;
    assert_eq!(
        further.iter().filter(is_known).count(),
        start.iter().filter(is_known).count()
    );
}

#[test]
fn an_image_on_an_object_reads_the_same_from_every_side() {
    let mut mesh = flat();
    let seen_from = |up: Vec3, turn: Mat3, mesh: &mut EditMesh| {
        mesh.positions_mut()
            .iter_mut()
            .for_each(|it| *it = turn * *it);
        let texture = image(laid(Laying::Object), |place| place.x > 0.01);
        let mut surface = SculptSurface::new(mesh);
        let mut stroke = SculptStroke::new(RAISE).with_texture(Some(texture));
        let outside = turn * Vec3::Y;
        stroke.touch(
            &mut surface,
            DabPlace {
                view: outside,
                ..at(0.0, 4.0)
            },
        );
        let right = up.cross(outside);
        let moved = mesh.positions().iter().zip(surface.mesh().positions());
        let moved: Vec<_> = moved
            .filter(|(from, to)| from.distance(**to) > 1e-4)
            .collect();
        assert!(!moved.is_empty());
        assert!(
            moved.iter().all(|(from, _)| from.dot(right) > 0.5),
            "{outside}"
        );
    };
    seen_from(Vec3::NEG_Z, Mat3::IDENTITY, &mut mesh);
    for angle in [0.0_f32, 90.0, 180.0, 270.0] {
        let turn = Mat3::from_rotation_y(angle.to_radians()) * Mat3::from_rotation_x(FRAC_PI_2);
        seen_from(Vec3::Y, turn, &mut flat());
    }
}

#[test]
fn chance_changes_each_touch_but_not_each_time_that_a_stroke_is_made() {
    let touched_with = |seed: u32, look: TextureLook, count: usize| {
        let mut texture = image(look, |place| place.x.rem_euclid(1.0) > 0.7);
        texture.seed = seed;
        moved(RAISE, texture, &vec![at(0.0, 8.0); count])
    };
    let touched = |look, count| touched_with(0, look, count);
    let turned = TextureLook {
        is_random: true,
        ..laid(Laying::View)
    };
    for look in [turned, laid(Laying::Random)] {
        assert_eq!(touched(look, 3), touched(look, 3));
        assert!(touched(look, 3).len() > touched(look, 1).len());
        assert_ne!(touched_with(1, look, 1), touched(look, 1));
    }
    let still = laid(Laying::View);
    assert_eq!(touched(still, 3), touched(still, 1));
}

#[test]
fn the_colors_of_an_image_can_say_where_the_surface_goes() {
    let look = TextureLook {
        is_relief: true,
        ..laid(Laying::View)
    };
    let texture = SculptTexture {
        pattern: Arc::new(|_| Vec3::new(0.75, 0.5, 1.0)),
        look,
        camera: Some(above(Vec3::Y * 20.0)),
        meters: Vec3::ONE,
        seed: 0,
    };
    let mesh = flat();
    let mut surface = SculptSurface::new(&mesh);
    let mut stroke = SculptStroke::new(RAISE).with_texture(Some(texture));
    stroke.touch(&mut surface, at(0.0, 1.5));
    let middle = mesh.positions().iter().position(|it| *it == Vec3::ZERO);
    let to = surface.mesh().position(middle.unwrap() as u32);
    assert!(to.distance(Vec3::new(0.5, 1.0, 0.0)) < 1e-4, "{to}");
}
