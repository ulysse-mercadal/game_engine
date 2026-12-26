use edit_mesh_types::{EditMesh, Weights};
use mesh_testing::mesh;
use mesh_tools_types::Fade;
use modeling_types::{Modifier, Places};
use weight_edit_modifier::WeightEdit;

/// The weights of four vertices once the modifier is applied. Those of the mask are 0, 0, 1 and 1.
///
/// # Arguments
///
/// * `edit` - The settings, without the group.
/// * `old` - The weights before.
fn edited(edit: WeightEdit, old: [Option<f32>; 4]) -> Vec<Option<f32>> {
    let mut dots: EditMesh = mesh(&[[0.0; 3]; 4], &[], &[]);
    let weights = Weights::default().with_group("weak", old);
    let mask = [None, Some(0.0), Some(1.0), Some(1.0)];
    dots.set_weights(weights.with_group("mask", mask)).unwrap();
    let edit = WeightEdit {
        group: "weak".to_owned(),
        ..edit
    };
    let result = edit.apply(&dots, &Places::default()).unwrap();
    assert_eq!(result.weights().value(3, 1), 1.0);
    (0..4)
        .map(|vertex| result.weights().find(vertex, 0))
        .collect()
}

const OLD: [Option<f32>; 4] = [Some(0.0), Some(0.25), Some(1.0), None];

#[test]
fn a_curve_and_a_mask_change_the_weights() {
    assert_eq!(edited(WeightEdit::default(), OLD), OLD);
    let inverted = WeightEdit {
        is_inverted: true,
        ..WeightEdit::default()
    };
    let expected = [Some(1.0), Some(0.75), Some(0.0), None];
    assert_eq!(edited(inverted.clone(), OLD), expected);
    let masked = WeightEdit {
        mask: "mask".to_owned(),
        strength: 0.5,
        ..inverted
    };
    let expected = [Some(0.0), Some(0.25), Some(0.5), None];
    assert_eq!(edited(masked, OLD), expected);
    let sharp = WeightEdit {
        fade: Fade::Sharp,
        ..WeightEdit::default()
    };
    assert_eq!(edited(sharp, OLD)[1], Some(0.0625));
}

#[test]
fn vertices_go_in_and_out_of_the_group() {
    let edit = WeightEdit {
        outside: 0.6,
        adds_from: Some(0.5),
        removes_below: Some(0.2),
        ..WeightEdit::default()
    };
    let new = edited(edit.clone(), OLD);
    assert_eq!(new[..3], [None, Some(0.25), Some(1.0)]);
    assert!((new[3].unwrap() - 0.6).abs() < 1e-6);
    let strict = WeightEdit {
        outside: 0.4,
        ..edit
    };
    assert_eq!(edited(strict, OLD)[3], None);
}
