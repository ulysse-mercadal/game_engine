use edit_mesh_types::{Domain, EditMesh, Topology};
use glam::{Mat3, Vec3, Vec4};
use mesh_testing::{ball, grid};
use sculpt_filters_editor::filters;
use sculpt_types::{ClothFeel, FilterWork, SculptEdit, SculptFilter};
use std::sync::Arc;

/// A filter that moves cloth, and did nothing yet.
///
/// # Arguments
///
/// * `id` - Its id, without what they all start with.
/// * `mesh` - What it changes.
/// * `free` - How much each vertex can move.
fn work(id: &str, mesh: &EditMesh, free: impl Fn(Vec3) -> f32) -> FilterWork {
    let id = format!("sculpt.cloth_{id}");
    let kind = filters().find(|kind| kind.id == id).unwrap();
    let filter = SculptFilter {
        effect: kind.effect,
        way: kind.way,
        center: Vec3::ZERO,
        color: Vec4::ZERO,
        cloth: ClothFeel::USUAL,
        down: Vec3::NEG_Y,
        goals: Vec::new(),
        seed: 0,
        axes: [true; 3],
        to_axes: Mat3::IDENTITY,
        free: mesh.positions().iter().map(|place| free(*place)).collect(),
        groups: vec![0; mesh.count(Domain::Face)],
    };
    let topology = Arc::new(Topology::new(mesh));
    FilterWork::new(filter, Arc::new(mesh.clone()), topology)
}

/// Where the vertices are with an amount.
///
/// # Arguments
///
/// * `work` - The filter.
/// * `amount` - The amount.
fn places(work: &mut FilterWork, amount: f32) -> Vec<Vec3> {
    match work.go_to(amount) {
        SculptEdit::Places(places) => places,
        _ => panic!("cloth has places"),
    }
}

/// The mean distance from the origin.
///
/// # Arguments
///
/// * `places` - Some points.
fn size(places: &[Vec3]) -> f32 {
    places.iter().map(|place| place.length()).sum::<f32>() / places.len() as f32
}

#[test]
fn cloth_that_is_held_by_two_sides_hangs() {
    let mesh = grid(20);
    let is_free = |place: Vec3| f32::from(place.x > 0.0 && place.x < 20.0);
    let mut work = work("gravity", &mesh, is_free);
    let hanging = places(&mut work, 1.0);
    for (before, after) in mesh.positions().iter().zip(&hanging) {
        if is_free(*before) == 0.0 {
            assert_eq!(before, after);
        }
    }
    let middle = mesh
        .positions()
        .iter()
        .position(|it| it.x == 10.0 && it.z == 10.0);
    let low = hanging[middle.unwrap()].y;
    assert!(low < -1.0 && low > -10.0, "{low}");
    let up = places(&mut work, -1.0);
    assert!((up[middle.unwrap()].y + low).abs() < 0.2);
}

#[test]
fn a_cloth_filter_gives_the_same_whatever_the_amounts_before() {
    let mesh = ball(16);
    for id in ["gravity", "inflate", "grow", "pinch", "scale"] {
        let mut once = work(id, &mesh, |_| 1.0);
        let mut often = work(id, &mesh, |_| 1.0);
        for amount in [0.3, 1.7, -0.6, 0.02] {
            places(&mut often, amount);
        }
        assert_eq!(places(&mut once, 0.77), places(&mut often, 0.77), "{id}");
        assert_eq!(places(&mut often, 0.0), mesh.positions(), "{id}");
        assert_eq!(places(&mut once, -0.77), places(&mut often, -0.77), "{id}");
    }
}

#[test]
fn cloth_gets_larger_or_smaller() {
    let mesh = ball(16);
    let before = size(mesh.positions());
    for (id, way) in [
        ("inflate", 1.0),
        ("grow", 1.0),
        ("pinch", -1.0),
        ("scale", 1.0),
    ] {
        let mut work = work(id, &mesh, |_| 1.0);
        let more = size(&places(&mut work, 1.0));
        let less = size(&places(&mut work, -1.0));
        assert!(
            (more - before) * way > before * 0.01,
            "{id}: {before} {more}"
        );
        assert!(
            (less - before) * way < before * -0.01,
            "{id}: {before} {less}"
        );
    }
}
