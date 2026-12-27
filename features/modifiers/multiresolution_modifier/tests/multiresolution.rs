//! Sculpting through the levels of a mesh.

use edit_mesh_types::{Domain, EditMesh, names};
use glam::{Vec3, Vec4};
use mesh_levels_types::with_level_count;
use mesh_testing::{cube, grid};
use modeling_types::{Modifier, ModifierError, Places};
use multiresolution_modifier::Multiresolution;
use std::sync::Arc;

/// The mesh that is drawn at a level.
///
/// # Arguments
///
/// * `mesh` - The mesh with the details.
/// * `levels` - The level.
fn shown(mesh: &EditMesh, levels: u32) -> EditMesh {
    let modifier = Multiresolution::new(levels, 0);
    modifier.apply(mesh, &Places::default()).unwrap()
}

#[test]
fn a_mesh_shows_the_levels_that_it_has() {
    let mesh = with_level_count(&cube(), 2);
    let faces = [0, 1, 2, 5].map(|levels| shown(&mesh, levels).count(Domain::Face));
    assert_eq!(faces, [6, 24, 96, 96]);
    assert!(shown(&mesh, 0).relief().is_none());
    assert_eq!(shown(&cube(), 3), cube());
}

#[test]
fn what_is_sculpted_stays_on_its_level() {
    let mesh = with_level_count(&cube(), 3);
    let modifier = Multiresolution::new(3, 2);
    let mut sculpted = modifier.to_sculpt(&mesh).unwrap();
    sculpted.positions_mut()[20] += Vec3::splat(0.2);
    let kept = modifier.sculpted(&mesh, &sculpted).unwrap();
    assert_eq!(kept.positions(), mesh.positions());
    let again = modifier.to_sculpt(&kept).unwrap();
    assert!(again.position(20).distance(sculpted.position(20)) < 1e-4);
    assert_ne!(shown(&kept, 3).positions(), shown(&mesh, 3).positions());
}

#[test]
fn the_details_can_be_left_out() {
    let flat = with_level_count(&cube(), 2);
    let modifier = Multiresolution::new(2, 2);
    let start = modifier.to_sculpt(&flat).unwrap();
    let mut sculpted = start.clone();
    sculpted.positions_mut()[20] += Vec3::splat(0.2);
    let mesh = modifier.sculpted(&flat, &sculpted).unwrap();
    let without = modifier.without_details(&mesh).unwrap().unwrap();
    assert_eq!(without.positions(), start.positions());
    let coarse = Multiresolution::new(2, 0);
    assert_eq!(coarse.without_details(&mesh).unwrap(), None);
}

#[test]
fn the_mesh_itself_is_sculpted_below_its_levels() {
    let modifier = Multiresolution::new(2, 0);
    assert!(!modifier.is_sculpted(&cube()));
    let mesh = with_level_count(&cube(), 2);
    assert!(modifier.is_sculpted(&mesh));
    let mut sculpted = modifier.to_sculpt(&mesh).unwrap();
    assert!(sculpted.relief().is_none());
    sculpted.positions_mut()[0] = Vec3::ZERO;
    let kept = modifier.sculpted(&mesh, &sculpted).unwrap();
    assert_eq!(kept.positions(), sculpted.positions());
    assert_eq!(kept.relief(), mesh.relief());
}

/// The mask of a mesh.
///
/// # Arguments
///
/// * `mesh` - The mesh.
fn mask(mesh: &EditMesh) -> &[f32] {
    mesh.values(Domain::Vertex, names::MASK).unwrap()
}

#[test]
fn what_is_painted_is_the_same_on_every_level() {
    let mesh = with_level_count(&cube(), 2);
    let [fine, coarse] = [2, 0].map(|level| Multiresolution::new(0, level));
    let mut painted = fine.to_sculpt(&mesh).unwrap();
    let count = painted.count(Domain::Vertex);
    let whole = vec![1.0_f32; count];
    painted
        .set_values(Domain::Vertex, names::MASK, whole)
        .unwrap();
    let mesh = fine.sculpted(&mesh, &painted).unwrap();
    let mut below = coarse.to_sculpt(&mesh).unwrap();
    assert_eq!(mask(&below), [1.0; 8]);
    below.values_mut::<f32>(Domain::Vertex, names::MASK)[0] = 0.0;
    let mesh = coarse.sculpted(&mesh, &below).unwrap();
    assert_eq!(mask(&coarse.to_sculpt(&mesh).unwrap()), mask(&below));
    let above = fine.to_sculpt(&mesh).unwrap();
    assert_eq!(mask(&above)[0], 0.0);
    assert!(mask(&above).iter().any(|it| (0.2..0.8).contains(it)));
    assert!(mask(&above).contains(&1.0));
    below.remove_values(Domain::Vertex, names::MASK);
    let mesh = coarse.sculpted(&mesh, &below).unwrap();
    let above = fine.to_sculpt(&mesh).unwrap();
    assert!(above.values::<f32>(Domain::Vertex, names::MASK).is_none());
}

#[test]
fn the_details_are_those_of_the_mesh_that_is_edited() {
    let mesh = Arc::new(with_level_count(&cube(), 1));
    let places = Places::default().with_edited(mesh.clone());
    let modifier = Multiresolution::new(1, 0);
    let mut bent = mesh.without_relief();
    bent.positions_mut()[0] *= 2.0;
    let shown = modifier.apply(&bent, &places).unwrap();
    assert_eq!(shown.count(Domain::Face), 24);
    let error = modifier.apply(&grid(2), &places).unwrap_err();
    assert!(error.to_string().contains("before what changes them"));
}

#[test]
fn other_faces_are_refused() {
    let mesh = with_level_count(&cube(), 1);
    let modifier = Multiresolution::new(1, 1);
    let error = modifier.sculpted(&mesh, &cube()).unwrap_err();
    let reason = "the faces cannot change with several levels";
    assert_eq!(error.to_string(), reason);
}

#[test]
fn too_many_faces_are_refused() {
    let mesh = with_level_count(&grid(16), 7);
    let error = Multiresolution::new(0, 7).to_sculpt(&mesh).unwrap_err();
    assert_eq!(error, ModifierError::too_large());
    assert!(Multiresolution::new(0, 2).to_sculpt(&mesh).is_ok());
}

/// Everything becomes the same at a coarse level, where the points between the vertices were already there.
#[test]
fn what_is_painted_on_a_coarse_level_stays_between_nothing_and_all() {
    for (level, goal) in [(0, 1.0), (1, 1.0), (0, 0.0), (1, 0.0)] {
        let mesh = with_level_count(&cube(), 2);
        let [coarse, fine] = [level, 2].map(|level| Multiresolution::new(0, level));
        let below = coarse.to_sculpt(&mesh).unwrap().count(Domain::Vertex);
        let mut painted = fine.to_sculpt(&mesh).unwrap();
        let mask = (0..painted.count(Domain::Vertex)).map(|vertex| {
            let is_below = vertex < below;
            if is_below { 1.0 - goal } else { goal }
        });
        let mask: Vec<f32> = mask.collect();
        let colors: Vec<_> = mask.iter().map(|cover| Vec4::splat(*cover)).collect();
        let stored = painted.set_values(Domain::Vertex, names::COLOR, colors);
        stored.unwrap();
        let stored = painted.set_values(Domain::Vertex, names::MASK, mask);
        stored.unwrap();
        let mesh = fine.sculpted(&mesh, &painted).unwrap();
        let mut painted = coarse.to_sculpt(&mesh).unwrap();
        let mask = painted.values_mut::<f32>(Domain::Vertex, names::MASK);
        mask.fill(goal);
        let colors = painted.values_mut::<Vec4>(Domain::Vertex, names::COLOR);
        colors.fill(Vec4::splat(goal));
        let mesh = coarse.sculpted(&mesh, &painted).unwrap();
        let shown = fine.to_sculpt(&mesh).unwrap();
        let mask = shown.values::<f32>(Domain::Vertex, names::MASK).unwrap();
        assert!(mask.iter().all(|it| *it == goal), "{level}: {mask:?}");
        let colors = shown.values::<Vec4>(Domain::Vertex, names::COLOR);
        let mut colors = colors.unwrap().iter();
        assert!(colors.all(|it| *it == Vec4::splat(goal)), "{level}");
    }
}
