use edit_mesh_types::{Domain, EditMesh, Topology, names};
use glam::{Mat3, Vec3, Vec4};
use mesh_testing::grid;
use sculpt_filters_editor::filters;
use sculpt_types::{ClothFeel, FilterWork, SculptEdit, SculptFilter};
use std::sync::Arc;

const RED: Vec4 = Vec4::new(1.0, 0.0, 0.0, 1.0);

/// The colors that a filter gives to a line of squares.
///
/// # Arguments
///
/// * `id` - The filter, without the name of the feature.
/// * `color` - The color before, the same for each vertex.
/// * `amount` - How strong the filter is.
fn filtered(id: &str, color: Vec4, amount: f32) -> Vec4 {
    let mut mesh = grid(2);
    mesh.values_mut::<Vec4>(Domain::Vertex, names::COLOR)
        .fill(color);
    let free = vec![1.0; mesh.count(Domain::Vertex)];
    colors(&mut work(id, &mesh, free), amount)[0]
}

/// A filter that lays red and did nothing yet.
///
/// # Arguments
///
/// * `id` - Its id, without the name of the feature.
/// * `mesh` - What it changes.
/// * `free` - How much each vertex can change.
fn work(id: &str, mesh: &EditMesh, free: Vec<f32>) -> FilterWork {
    let id = format!("sculpt.color_{id}");
    let kind = filters().find(|kind| kind.id == id).unwrap();
    let filter = SculptFilter {
        effect: kind.effect,
        way: kind.way,
        center: Vec3::ZERO,
        color: RED,
        cloth: ClothFeel::USUAL,
        down: Vec3::NEG_Y,
        goals: Vec::new(),
        seed: 0,
        axes: [true; 3],
        to_axes: Mat3::IDENTITY,
        free,
        groups: vec![0; mesh.count(Domain::Face)],
    };
    let topology = Arc::new(Topology::new(mesh));
    FilterWork::new(filter, Arc::new(mesh.clone()), topology)
}

/// The color of each vertex after a filter, or of each corner.
///
/// # Arguments
///
/// * `work` - The filter.
/// * `amount` - How strong it is.
fn colors(work: &mut FilterWork, amount: f32) -> Vec<Vec4> {
    match work.go_to(amount) {
        SculptEdit::Colors(colors) => colors.values,
        other => panic!("{other:?}"),
    }
}

/// Checks that two colors are the same.
///
/// # Arguments
///
/// * `found` - The first one.
/// * `expected` - The second one.
fn assert_close(found: Vec4, expected: Vec4) {
    assert!(found.distance(expected) < 1e-4, "{found} is not {expected}");
}

#[test]
fn each_filter_changes_a_color_its_own_way() {
    let orange = Vec4::new(0.8, 0.4, 0.2, 1.0);
    let expected = [
        ("fill", 0.5, orange.lerp(RED, 0.5)),
        ("fill", -1.0, Vec4::ZERO),
        ("hue", 1.0 / 3.0, Vec4::new(0.2, 0.8, 0.4, 1.0)),
        ("saturation", -1.0, Vec4::new(0.8, 0.8, 0.8, 1.0)),
        ("value", -0.5, Vec4::new(0.4, 0.2, 0.1, 1.0)),
        ("brightness", 0.1, Vec4::new(0.9, 0.5, 0.3, 1.0)),
        ("contrast", -1.0, Vec4::new(0.5, 0.5, 0.5, 1.0)),
        ("red", -0.3, Vec4::new(0.5, 0.4, 0.2, 1.0)),
        ("green", 0.3, Vec4::new(0.8, 0.7, 0.2, 1.0)),
        ("blue", 9.0, Vec4::new(0.8, 0.4, 1.0, 1.0)),
        ("smooth", 1.0, orange),
    ];
    for (id, amount, expected) in expected {
        assert_close(filtered(id, orange, amount), expected);
    }
}

/// What is painted halfway stays so, with the same color as if it was painted completely.
#[test]
fn a_filter_covers_as_much_as_before() {
    for kind in filters().filter(|kind| kind.changes_colors()) {
        let id = kind.id.strip_prefix("sculpt.color_").unwrap();
        if id == "fill" {
            continue;
        }
        let color = Vec4::new(0.8, 0.4, 0.2, 1.0);
        let whole = filtered(id, color, 0.4);
        assert_close(filtered(id, color * 0.5, 0.4), whole * 0.5);
        assert_eq!(filtered(id, Vec4::ZERO, 0.4), Vec4::ZERO, "{id}");
    }
}

#[test]
fn a_filter_starts_from_nothing_and_leaves_what_is_protected() {
    let mut mesh = grid(6);
    let all = mesh.values_mut::<Vec4>(Domain::Vertex, names::COLOR);
    for (index, color) in all.iter_mut().enumerate() {
        *color = Vec4::new(index as f32 / 49.0, 0.3, 0.1, 1.0);
    }
    let before = all.to_vec();
    let mut free = vec![1.0; before.len()];
    free[..20].fill(0.0);
    for kind in filters().filter(|kind| kind.changes_colors()) {
        let id = kind.id.strip_prefix("sculpt.color_").unwrap();
        let mut work = work(id, &mesh, free.clone());
        assert_eq!(colors(&mut work, 0.0), before, "{id}");
        let after = colors(&mut work, 0.35);
        assert_eq!(after[..20], before[..20], "{id}");
        assert_ne!(after[20..], before[20..], "{id}");
        colors(&mut work, 0.9);
        colors(&mut work, 0.1);
        assert_eq!(colors(&mut work, 0.35), after, "{id}");
    }
}

/// Two faces keep different colors at the vertices that they share, unless they are mixed.
#[test]
fn each_corner_changes_from_its_own_color() {
    let mut mesh = grid(4);
    let blue = Vec4::new(0.0, 0.0, 1.0, 1.0);
    let green = Vec4::new(0.0, 1.0, 0.0, 1.0);
    let corners = mesh.faces().enumerate();
    let corners = corners.flat_map(|(face, corners)| {
        let color = if face % 2 == 0 { RED } else { blue };
        vec![color; corners.len()]
    });
    let corners: Vec<_> = corners.collect();
    mesh.set_values(Domain::Corner, names::COLOR, corners.clone())
        .unwrap();
    let free = vec![1.0; mesh.count(Domain::Vertex)];
    let turned = colors(&mut work("hue", &mesh, free.clone()), 1.0 / 3.0);
    for (before, after) in corners.iter().zip(turned) {
        assert_close(after, if *before == RED { green } else { RED });
    }
    let mixed = colors(&mut work("smooth", &mesh, free), 1.0);
    let far = mixed.iter().map(|color| color.distance(mixed[0]));
    assert!(far.fold(0.0, f32::max) < 0.5);
}
