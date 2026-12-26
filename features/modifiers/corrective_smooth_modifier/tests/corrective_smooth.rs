use corrective_smooth_modifier::CorrectiveSmooth;
use edit_mesh_types::EditMesh;
use glam::{Quat, Vec3};
use mesh_testing::{ball, cube, grid};
use modeling_types::{Modifier, Places};
use std::sync::Arc;

/// Puts the modifier after something that moved the vertices.
///
/// # Arguments
///
/// * `edited` - The mesh that the user edits.
/// * `change` - What moved each vertex.
fn corrected(edited: &EditMesh, change: impl Fn(Vec3) -> Vec3) -> [EditMesh; 2] {
    corrected_by(&CorrectiveSmooth::default(), edited, change)
}

/// The same with other settings.
///
/// # Arguments
///
/// * `smooth` - The settings.
/// * `edited` - The mesh that the user edits.
/// * `change` - What moved each vertex.
fn corrected_by(
    smooth: &CorrectiveSmooth,
    edited: &EditMesh,
    change: impl Fn(Vec3) -> Vec3,
) -> [EditMesh; 2] {
    let mut moved = edited.clone();
    let places = moved.positions_mut().iter_mut();
    places.for_each(|place| *place = change(*place));
    let places = Places::default().with_edited(Arc::new(edited.clone()));
    let result = smooth.apply(&moved, &places);
    [moved, result.unwrap()]
}

/// The largest distance between the vertices of two meshes.
///
/// # Arguments
///
/// * `one` - A mesh.
/// * `other` - The other one.
fn gap(one: &EditMesh, other: &EditMesh) -> f32 {
    let pairs = one.positions().iter().zip(other.positions());
    pairs
        .map(|(one, other)| one.distance(*other))
        .fold(0.0, f32::max)
}

#[test]
fn what_turns_without_folds_does_not_change() {
    let turn = Quat::from_rotation_y(1.2) * Quat::from_rotation_z(0.4);
    for mesh in [cube(), ball(8), grid(3)] {
        let [moved, result] = corrected(&mesh, |place| turn * place + Vec3::X);
        assert!(gap(&moved, &result) < 1e-3, "{}", gap(&moved, &result));
    }
}

#[test]
fn many_steps_do_not_change_what_only_turned_either() {
    let mut long = ball(12);
    let places = long.positions_mut().iter_mut();
    places.for_each(|place| place.y *= 3.0);
    for mesh in [cube(), ball(6), ball(24), long] {
        for (repeat, angle) in [(50, 0.5), (50, 3.1), (100, 2.0), (1000, 2.0)] {
            let smooth = CorrectiveSmooth {
                repeat,
                ..CorrectiveSmooth::default()
            };
            let axis = Vec3::new(1.0, 2.0, -0.5).normalize();
            let turn = Quat::from_axis_angle(axis, angle);
            let change = |place| turn * place + Vec3::new(1.0, 2.0, 0.5);
            let [moved, result] = corrected_by(&smooth, &mesh, change);
            let gap = gap(&moved, &result);
            assert!(gap < 2e-3, "{repeat} {angle} {gap}");
        }
    }
}

#[test]
fn a_fold_is_smoothed() {
    let [folded, result] = corrected(&grid(8), |place| match place == Vec3::new(4.0, 0.0, 4.0) {
        true => place + Vec3::Y * 2.0,
        false => place,
    });
    let top = |mesh: &EditMesh| mesh.positions().iter().map(|it| it.y).fold(0.0, f32::max);
    assert!(top(&result) < top(&folded) * 0.5, "{}", top(&result));
}

#[test]
fn the_vertices_must_be_those_that_are_edited() {
    let places = Places::default().with_edited(Arc::new(grid(1)));
    assert!(
        CorrectiveSmooth::default()
            .apply(&grid(2), &places)
            .is_err()
    );
}
