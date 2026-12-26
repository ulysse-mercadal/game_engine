use edit_mesh_types::{EditMesh, Weight, Weights};
use free_deform_modifier::FreeDeform;
use glam::{Quat, Vec3};
use mesh_testing::grid;
use modeling_types::{Modifier, ModifierError, Places};
use std::sync::Arc;

/// Moves the anchors of a mesh, then applies the modifier.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `is_anchor` - Whether a vertex holds the others, from where it is.
/// * `change` - Where an anchor goes.
fn deformed(
    mut mesh: EditMesh,
    is_anchor: impl Fn(Vec3) -> bool,
    change: impl Fn(Vec3) -> Vec3,
) -> Result<EditMesh, ModifierError> {
    let anchor = Weight {
        group: 0,
        value: 1.0,
    };
    let vertices = mesh.positions().iter();
    let vertices = vertices.map(|place| {
        if is_anchor(*place) {
            vec![anchor]
        } else {
            Vec::new()
        }
    });
    let weights = Weights::new(vec!["anchors".to_owned()], vertices.collect()).unwrap();
    mesh.set_weights(weights).unwrap();
    let places = Places::default().with_edited(Arc::new(mesh.clone()));
    for place in mesh.positions_mut() {
        if is_anchor(*place) {
            *place = change(*place);
        }
    }
    let deform = FreeDeform {
        anchors: "anchors".to_owned(),
        repeat: 10,
    };
    deform.apply(&mesh, &places)
}

#[test]
fn the_rest_turns_with_the_anchors() {
    let turn = Quat::from_rotation_x(0.8);
    let is_side = |place: Vec3| place.x < 1.5;
    let result = deformed(grid(4), is_side, |place| turn * place).unwrap();
    for (old, new) in grid(4).positions().iter().zip(result.positions()) {
        assert!(new.distance(turn * *old) < 0.05, "{old} {new}");
    }
}

#[test]
fn a_sheet_bends_between_its_ends() {
    let is_end = |place: Vec3| place.x < 0.5 || place.x > 3.5;
    let lift = |place: Vec3| {
        if place.x > 2.0 {
            place + Vec3::Y
        } else {
            place
        }
    };
    let result = deformed(grid(4), is_end, lift).unwrap();
    let middle: Vec<_> = result
        .positions()
        .iter()
        .filter(|it| it.x > 1.5 && it.x < 2.5)
        .collect();
    assert_eq!(middle.len(), 5);
    assert!(
        middle.iter().all(|it| (it.y - 0.5).abs() < 0.1),
        "{middle:?}"
    );
}

#[test]
fn it_needs_anchors() {
    assert!(deformed(grid(2), |_| false, |place| place).is_err());
    let places = Places::default().with_edited(Arc::new(grid(2)));
    assert!(FreeDeform::default().apply(&grid(2), &places).is_err());
}
