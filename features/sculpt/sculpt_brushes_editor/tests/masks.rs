use edit_mesh_types::{EditMesh, Topology};
use glam::{Affine3A, Vec3};
use mesh_testing::grid;
use sculpt_brushes_editor::mask_changes;
use sculpt_types::MaskInput;

/// How many squares are on each side of the ground.
const SIZE: u32 = 6;

/// The vertex of the ground at a place.
///
/// # Arguments
///
/// * `mesh` - The ground.
/// * `x` - Its place along X.
/// * `z` - Its place along Z.
fn at(mesh: &EditMesh, x: u32, z: u32) -> usize {
    let place = Vec3::new(x as f32, 0.0, z as f32);
    let mut places = mesh.positions().iter();
    let is_there = |it: &Vec3| (*it - place).with_y(0.0).length() < 0.1;
    places.position(is_there).unwrap()
}

/// The mask once it is changed.
///
/// # Arguments
///
/// * `id` - The change, without the name of the feature.
/// * `mesh` - The mesh.
/// * `mask` - The mask before.
/// * `seed` - For what is at random.
fn changed(id: &str, mesh: &EditMesh, mask: &[f32], seed: u32) -> Vec<f32> {
    let id = format!("sculpt.{id}");
    let mut all = mask_changes();
    let change = all.find(|change| change.id == id).unwrap();
    (change.change)(&MaskInput {
        mesh,
        topology: &Topology::new(mesh),
        mask,
        seed,
    })
}

/// Flat ground where only the middle is protected.
fn dot() -> (EditMesh, Vec<f32>, usize) {
    let mesh = grid(SIZE);
    let middle = at(&mesh, 3, 3);
    let mut mask = vec![0.0; mesh.positions().len()];
    mask[middle] = 1.0;
    (mesh, mask, middle)
}

#[test]
fn every_change_stays_between_nothing_and_all() {
    let (mesh, mask, _) = dot();
    let mask = changed("mask_smooth", &mesh, &mask, 0);
    for change in mask_changes() {
        let id = change.id.strip_prefix("sculpt.").unwrap();
        let new = changed(id, &mesh, &mask, 4);
        assert_eq!(new.len(), mask.len(), "{id}");
        assert!(new.iter().all(|it| (0.0..=1.0).contains(it)), "{id}");
        assert_ne!(new, mask, "{id} changes nothing");
    }
}

#[test]
fn a_mask_grows_and_shrinks_by_one_edge() {
    let (mesh, mask, middle) = dot();
    let grown = changed("mask_grow", &mesh, &mask, 0);
    assert_eq!(grown.iter().sum::<f32>(), 5.0);
    assert_eq!(grown[at(&mesh, 3, 4)], 1.0);
    assert_eq!(changed("mask_shrink", &mesh, &grown, 0), mask);
    let smooth = changed("mask_smooth", &mesh, &mask, 0);
    assert_eq!([smooth[middle], smooth[at(&mesh, 2, 3)]], [0.5, 0.125]);
    let hard = changed("mask_sharpen", &mesh, &smooth, 0);
    assert!(hard[middle] > smooth[middle]);
}

#[test]
fn the_contrast_leaves_the_middle() {
    let mesh = grid(1);
    let mask = [0.0, 0.3, 0.5, 0.8];
    let more = changed("mask_more_contrast", &mesh, &mask, 0);
    for (found, expected) in more.iter().zip([0.0, 0.2, 0.5, 0.95]) {
        assert!((found - expected).abs() < 1e-6, "{more:?}");
    }
    let less = changed("mask_less_contrast", &mesh, &more, 0);
    assert!((less[1] - 0.3).abs() < 1e-6);
    let opposite = changed("mask_invert", &mesh, &mask, 0);
    assert_eq!(opposite, [1.0, 0.7, 0.5, 1.0 - 0.8]);
}

#[test]
fn the_shape_gives_a_mask() {
    let (mut mesh, mask, middle) = dot();
    let borders = changed("mask_borders", &mesh, &mask, 0);
    assert_eq!(borders.iter().sum::<f32>(), (SIZE * 4) as f32);
    assert_eq!(borders[middle], 0.0);
    let top = at(&mesh, 1, 1);
    mesh.positions_mut()[middle].y = -1.0;
    mesh.positions_mut()[top].y = 1.0;
    let hollows = changed("mask_hollows", &mesh, &mask, 0);
    assert_eq!([hollows[middle], hollows[top]], [1.0, 0.0]);
}

#[test]
fn chance_gives_one_value_to_each_part() {
    let count = grid(2).positions().len();
    let mesh = grid(2).joined(&grid(2), Affine3A::IDENTITY);
    let mask = vec![0.0; count * 2];
    let parts = changed("mask_random_parts", &mesh, &mask, 1);
    let (first, second) = parts.split_at(count);
    assert!(first.iter().all(|it| *it == first[0]));
    assert!(second.iter().all(|it| *it == second[0]));
    assert_ne!(first[0], second[0]);
    let one = changed("mask_random", &mesh, &mask, 1);
    assert_ne!(one[0], one[1]);
    assert_ne!(one, changed("mask_random", &mesh, &mask, 2));
}
