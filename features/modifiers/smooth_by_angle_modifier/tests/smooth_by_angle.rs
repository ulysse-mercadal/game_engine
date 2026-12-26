use edit_mesh_types::{Domain, EditMesh, names};
use mesh_testing::{cube, grid};
use modeling_types::{Modifier, Places};
use smooth_by_angle_modifier::SmoothByAngle;

/// How many edges are sharp once the modifier is applied.
///
/// # Arguments
///
/// * `angle` - The angle, in degrees.
/// * `mesh` - The mesh before.
fn sharp(angle: f32, mesh: &EditMesh) -> usize {
    let modifier = SmoothByAngle {
        angle: angle.to_radians(),
    };
    let smoothed = modifier.apply(mesh, &Places::default()).unwrap();
    let sharp = smoothed.values::<bool>(Domain::Edge, names::SHARP);
    sharp.map_or(0, |sharp| sharp.iter().filter(|it| **it).count())
}

#[test]
fn edges_are_sharp_where_the_surface_turns_enough() {
    assert_eq!(sharp(30.0, &cube()), 12);
    assert_eq!(sharp(100.0, &cube()), 0);
    assert_eq!(sharp(30.0, &grid(2)), 0);
}

#[test]
fn what_the_user_marked_stays_sharp() {
    let mut sheet = grid(2);
    sheet.values_mut::<bool>(Domain::Edge, names::SHARP)[0] = true;
    assert_eq!(sharp(30.0, &sheet), 1);
}
