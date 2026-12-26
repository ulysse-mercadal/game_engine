use edit_mesh_types::Weights;
use mesh_testing::mesh;
use modeling_types::{Modifier, Places};
use weight_mix_modifier::{Mix, WeightMix, Which};

/// The weights of the group "one" once the modifier is applied: the vertices are in this group, in both, in
/// "other" and in none.
///
/// # Arguments
///
/// * `mix` - The settings, without the groups.
fn mixed(mix: WeightMix) -> [Option<f32>; 4] {
    let mut dots = mesh(&[[0.0; 3]; 4], &[], &[]);
    let one = Weights::default().with_group("one", [Some(0.5), Some(0.75), None, None]);
    let both = one.with_group("other", [None, Some(0.5), Some(1.0), None]);
    dots.set_weights(both).unwrap();
    let mix = WeightMix {
        group: "one".to_owned(),
        other: "other".to_owned(),
        ..mix
    };
    let result = mix.apply(&dots, &Places::default()).unwrap();
    [0, 1, 2, 3].map(|vertex| result.weights().find(vertex, 0))
}

#[test]
fn two_weights_make_one() {
    let expected = [
        (Mix::Replace, 0.5),
        (Mix::Add, 1.0),
        (Mix::Subtract, 0.25),
        (Mix::Multiply, 0.375),
        (Mix::Divide, 1.0),
        (Mix::Difference, 0.25),
        (Mix::Average, 0.625),
        (Mix::Lowest, 0.5),
        (Mix::Highest, 0.75),
    ];
    for (mix, value) in expected {
        let settings = WeightMix {
            mix,
            ..WeightMix::default()
        };
        assert_eq!(
            mixed(settings),
            [Some(0.5), Some(value), None, None],
            "{mix:?}"
        );
    }
}

#[test]
fn the_vertices_that_change_are_chosen() {
    let expected = [
        (Which::All, [Some(0.25), Some(0.5), Some(1.0), Some(0.25)]),
        (Which::First, [Some(0.25), Some(0.5), None, None]),
        (Which::Other, [Some(0.5), Some(0.5), Some(1.0), None]),
        (Which::Any, [Some(0.25), Some(0.5), Some(1.0), None]),
    ];
    for (vertices, values) in expected {
        let settings = WeightMix {
            vertices,
            other_outside: 0.25,
            ..WeightMix::default()
        };
        assert_eq!(mixed(settings), values, "{vertices:?}");
    }
}

#[test]
fn weights_are_spread_from_zero_to_one() {
    let settings = WeightMix {
        mix: Mix::Add,
        vertices: Which::Any,
        normalizes: true,
        ..WeightMix::default()
    };
    let expected = [Some(0.0), Some(1.0), Some(0.5 / 0.75), None];
    assert_eq!(mixed(settings), expected);
}

#[test]
fn only_the_weights_that_change_are_spread() {
    let settings = WeightMix {
        mix: Mix::Add,
        vertices: Which::Both,
        normalizes: true,
        ..WeightMix::default()
    };
    let before = mixed(WeightMix {
        strength: 0.0,
        ..WeightMix::default()
    });
    assert_eq!(mixed(settings)[0], before[0]);
}
