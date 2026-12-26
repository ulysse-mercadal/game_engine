use edit_mesh_types::{Domain, EditMesh, names};
use engine_api::ecs::Entity;
use glam::{Affine3A, Quat, Vec3};
use mesh_testing::{cube, grid, mesh};
use modeling_types::{Modifier, Places};
use std::sync::Arc;
use surface_deform_modifier::SurfaceDeform;

const SURFACE: Entity = Entity::new(1, 0);

/// Where points go with a sheet of four meters.
///
/// # Arguments
///
/// * `points` - The vertices that follow it.
/// * `change` - Moves a vertex of the sheet.
fn followed(points: &[[f32; 3]], change: impl Fn(Vec3) -> Vec3) -> Vec<Vec3> {
    let mut sheet = grid(4);
    let deform = SurfaceDeform::bound(SURFACE, sheet.positions().to_vec());
    sheet
        .positions_mut()
        .iter_mut()
        .for_each(|place| *place = change(*place));
    let places = Places::default().with(SURFACE, Affine3A::IDENTITY);
    let places = places.with_mesh(SURFACE, Arc::new(sheet));
    let result: EditMesh = deform.apply(&mesh(points, &[], &[]), &places).unwrap();
    result.positions().to_vec()
}

#[test]
fn what_is_above_turns_with_the_surface() {
    let turn = Quat::from_rotation_z(1.1) * Quat::from_rotation_y(0.5);
    let points = [[1.2, 0.5, 2.7], [3.0, -0.3, 1.0], [5.0, 1.0, 2.0]];
    let ends = followed(&points, |place| turn * place + Vec3::Y);
    for (old, new) in points.iter().zip(ends) {
        let expected = turn * Vec3::from(*old) + Vec3::Y;
        assert!(new.distance(expected) < 1e-3, "{new} {expected}");
    }
}

#[test]
fn only_what_is_near_a_bump_goes_up() {
    let lift = |place: Vec3| match place == Vec3::new(1.0, 0.0, 1.0) {
        true => place + Vec3::Y,
        false => place,
    };
    let ends = followed(&[[1.0, 0.2, 1.0], [3.0, 0.2, 3.0]], lift);
    assert!((ends[0].y - 1.2).abs() < 0.05, "{}", ends[0]);
    assert!(
        ends[1].distance(Vec3::new(3.0, 0.2, 3.0)) < 1e-4,
        "{}",
        ends[1]
    );
}

#[test]
fn a_surface_with_other_vertices_has_to_be_bound_again() {
    let deform = SurfaceDeform::bound(SURFACE, grid(1).positions().to_vec());
    let places = Places::default().with(SURFACE, Affine3A::IDENTITY);
    assert!(deform.apply(&cube(), &places).is_err());
    let places = places.with_mesh(SURFACE, Arc::new(grid(2)));
    assert!(deform.apply(&cube(), &places).is_err());
}

/// What a cube becomes once the modifier is applied, with a surface that did not move.
///
/// # Arguments
///
/// * `deform` - The modifier.
/// * `surface` - The surface.
fn still(deform: &SurfaceDeform, surface: &EditMesh) -> EditMesh {
    let places = Places::default().with(SURFACE, Affine3A::IDENTITY);
    let places = places.with_mesh(SURFACE, Arc::new(surface.clone()));
    deform.apply(&cube(), &places).unwrap()
}

#[test]
fn other_faces_on_the_same_vertices_are_followed() {
    let points = [
        [0.0, 0.0, 0.0],
        [4.0, 0.0, 0.0],
        [4.0, 0.0, 4.0],
        [0.0, 0.0, 4.0],
    ];
    let triangles = mesh(&points, &[&[0, 1, 2], &[0, 2, 3]], &[]);
    let square = mesh(&points, &[&[0, 1, 2, 3]], &[]);
    let deform = SurfaceDeform::bound(SURFACE, triangles.positions().to_vec());
    for surface in [&triangles, &square, &triangles] {
        assert_eq!(still(&deform, surface), cube());
    }
}

#[test]
fn hidden_faces_are_followed_too() {
    let mut sheet = grid(4);
    let hidden = sheet.values_mut::<bool>(Domain::Face, names::HIDDEN);
    hidden.fill(true);
    let deform = SurfaceDeform::bound(SURFACE, sheet.positions().to_vec());
    let moved = sheet.positions_mut().iter_mut();
    moved.for_each(|place| *place += Vec3::Y);
    let ends = still(&deform, &sheet);
    for (old, new) in cube().positions().iter().zip(ends.positions()) {
        assert!(new.distance(*old + Vec3::Y) < 1e-4, "{old} {new}");
    }
}

#[test]
fn what_moved_since_only_gets_the_moves_of_the_surface() {
    let mut sheet = grid(4);
    let deform = SurfaceDeform::bound(SURFACE, sheet.positions().to_vec());
    let moved = sheet.positions_mut().iter_mut();
    moved.for_each(|place| *place += Vec3::Y);
    let places = Places::default().with(SURFACE, Affine3A::IDENTITY);
    let places = places.with_mesh(SURFACE, Arc::new(sheet));
    let places = places.with_edited(Arc::new(cube()));
    let mut before = cube();
    let twice = before.positions_mut().iter_mut();
    twice.for_each(|place| *place *= 2.0);
    let ends = deform.apply(&before, &places).unwrap();
    for (old, new) in before.positions().iter().zip(ends.positions()) {
        assert!(new.distance(*old + Vec3::Y) < 1e-4, "{old} {new}");
    }
}
