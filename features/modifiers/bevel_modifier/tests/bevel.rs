use bevel_modifier::{Bevel, Limit, Target};
use edit_mesh_types::{Domain, EditMesh, names};
use mesh_testing::{assert_ball, cube, grid};
use modeling_types::{Modifier, Places};

/// How many faces there are once the modifier is applied.
///
/// # Arguments
///
/// * `bevel` - The modifier.
/// * `mesh` - The mesh.
fn faces(bevel: &Bevel, mesh: &EditMesh) -> usize {
    let mesh = bevel.apply(mesh, &Places::default()).unwrap();
    mesh.count(Domain::Face)
}

#[test]
fn only_what_turns_is_cut() {
    let bevel = Bevel::default();
    assert_eq!(faces(&bevel, &cube()), 26);
    assert_eq!(faces(&bevel, &grid(3)), 9);
    let everything = Bevel {
        limit: Limit::Everything,
        ..Bevel::default()
    };
    assert!(faces(&everything, &grid(3)) > 9);
}

#[test]
fn edges_can_have_a_weight() {
    let mut cube = cube();
    let weighted = Bevel {
        limit: Limit::Weight,
        ..Bevel::default()
    };
    assert_eq!(faces(&weighted, &cube), 6);
    cube.values_mut::<f32>(Domain::Edge, names::BEVEL_WEIGHT)[2] = 0.5;
    assert_eq!(faces(&weighted, &cube), 7);
}

#[test]
fn corners_can_be_cut_instead() {
    let bevel = Bevel {
        target: Target::Vertices,
        segments: 0,
        ..Bevel::default()
    };
    let cut = bevel.apply(&cube(), &Places::default()).unwrap();
    assert_ball(&cut);
    assert_eq!(cut.count(Domain::Face), 14);
}
