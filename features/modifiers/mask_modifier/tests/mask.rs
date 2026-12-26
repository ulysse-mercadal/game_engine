use edit_mesh_types::{EditMesh, Weight, Weights};
use mask_modifier::Mask;
use mesh_testing::{counts, cube, grid, volume};
use modeling_types::{Modifier, Places};

/// A mesh with a group.
///
/// # Arguments
///
/// * `mesh` - The mesh.
/// * `value` - The weight of a vertex, from its place.
fn weighted(mut mesh: EditMesh, value: impl Fn(glam::Vec3) -> f32) -> EditMesh {
    let vertices = mesh.positions().iter();
    let vertices = vertices.map(|place| {
        let value = value(*place);
        vec![Weight { group: 0, value }]
    });
    let weights = Weights::new(vec!["left".to_owned()], vertices.collect());
    mesh.set_weights(weights.unwrap()).unwrap();
    mesh
}

/// What the modifier leaves.
///
/// # Arguments
///
/// * `mesh` - The mesh, with the group "left".
/// * `mask` - The settings, without the group.
fn masked(mesh: &EditMesh, mask: Mask) -> EditMesh {
    let group = "left".to_owned();
    let mask = Mask { group, ..mask };
    mask.apply(mesh, &Places::default()).unwrap()
}

#[test]
fn whole_faces_stay_or_go() {
    let sheet = weighted(grid(4), |place| if place.x < 2.5 { 1.0 } else { 0.0 });
    assert_eq!(counts(&masked(&sheet, Mask::default())), [15, 22, 8]);
    let other = Mask {
        is_inverted: true,
        ..Mask::default()
    };
    assert_eq!(counts(&masked(&sheet, other)), [10, 13, 4]);
    let unknown = Mask::default();
    assert_eq!(unknown.apply(&sheet, &Places::default()).unwrap(), sheet);
}

#[test]
fn faces_are_cut_where_the_weight_goes_across() {
    let sheet = weighted(grid(4), |place| place.x / 4.0);
    for (threshold, is_inverted, width) in [(0.3, false, 2.8), (0.3, true, 1.2), (0.5, false, 2.0)]
    {
        let mask = Mask {
            threshold,
            is_inverted,
            is_smooth: true,
            ..Mask::default()
        };
        let left = masked(&sheet, mask);
        let places = left.positions().iter().map(|place| place.x);
        let [low, high] = [
            places.clone().fold(9.0, f32::min),
            places.fold(0.0, f32::max),
        ];
        assert!((high - low - width).abs() < 1e-5, "{low} {high}");
        let columns = width.ceil() as usize;
        assert_eq!(counts(&left)[2], columns * 4);
        assert_eq!(counts(&left)[0], (columns + 1) * 5);
    }
}

#[test]
fn a_face_can_be_cut_in_two_pieces() {
    let corners = weighted(grid(1), |place| if place.x == place.z { 1.0 } else { 0.0 });
    let mask = |is_inverted| Mask {
        threshold: 0.25,
        is_inverted,
        is_smooth: true,
        ..Mask::default()
    };
    assert_eq!(counts(&masked(&corners, mask(false))), [6, 6, 2]);
    assert_eq!(counts(&masked(&corners, mask(true))), [6, 6, 1]);
    let half = weighted(cube(), |place| place.y);
    let half = masked(
        &half,
        Mask {
            threshold: 0.0,
            ..mask(false)
        },
    );
    assert_eq!(counts(&half), [8, 12, 5]);
    assert!(volume(&half).is_finite());
}

#[test]
fn a_cut_keeps_the_side_that_whole_faces_do() {
    let sheet = weighted(grid(4), |place| if place.x < 2.5 { 1.0 } else { 0.0 });
    let left = |threshold, is_smooth| {
        let mask = Mask {
            threshold,
            is_inverted: true,
            is_smooth,
            ..Mask::default()
        };
        counts(&masked(&sheet, mask))
    };
    for threshold in [0.0, 1.0] {
        assert_eq!(left(threshold, true), left(threshold, false), "{threshold}");
    }
}
