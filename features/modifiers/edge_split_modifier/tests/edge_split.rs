use edge_split_modifier::EdgeSplit;
use edit_mesh_types::{Domain, EditMesh, names};
use mesh_testing::{all, counts, cube, edge, grid, sides, volume};
use modeling_types::{Modifier, Places};

/// The mesh once the modifier is applied.
///
/// # Arguments
///
/// * `split` - The settings.
/// * `mesh` - The mesh before.
fn apply(split: &EdgeSplit, mesh: &EditMesh) -> EditMesh {
    split.apply(mesh, &Places::default()).unwrap()
}

/// A flat sheet with a sharp line of edges in the middle.
///
/// # Arguments
///
/// * `ends` - The vertices of these edges.
fn marked(ends: &[[u32; 2]]) -> EditMesh {
    let mut sheet = grid(2);
    for [a, b] in ends {
        let line = edge(&sheet, *a, *b);
        sheet.values_mut::<bool>(Domain::Edge, names::SHARP)[line as usize] = true;
    }
    sheet
}

#[test]
fn the_sides_of_a_cube_come_apart() {
    let split = EdgeSplit::default();
    let apart = apply(&split, &cube());
    assert_eq!(counts(&apart), [24, 24, 6]);
    assert_eq!(volume(&apart), volume(&cube()));
    let selected = apply(&split, &all(cube()));
    let selected = selected.values::<bool>(Domain::Edge, names::SELECTED);
    assert!(selected.unwrap().iter().all(|it| *it));
    let flat = EdgeSplit {
        angle: Some(2.0),
        ..split
    };
    assert_eq!(apply(&flat, &cube()), cube());
}

#[test]
fn sharp_edges_open_when_they_go_across() {
    let [across, half] = [marked(&[[3, 4], [4, 5]]), marked(&[[3, 4]])];
    let split = EdgeSplit::default();
    let halves = apply(&split, &across);
    assert_eq!(counts(&halves), [12, 14, 4]);
    assert_eq!(sides(&halves), sides(&across));
    assert_eq!(counts(&apply(&split, &half)), [10, 13, 4]);
    let ignores = EdgeSplit {
        cuts_sharp: false,
        angle: None,
    };
    assert_eq!(apply(&ignores, &across), across);
}
