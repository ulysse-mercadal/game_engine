use edit_mesh_types::Weights;
use engine_api::ecs::Entity;
use glam::{Affine3A, Vec3};
use mesh_testing::{cube, mesh};
use modeling_types::{Modifier, Places};
use std::sync::Arc;
use weight_proximity_modifier::{Measure, WeightProximity};

const OBJECT: Entity = Entity::new(1, 0);

/// The weights of vertices along a line that leaves a cube, at 1, 3 and 4 meters from its center. The last
/// one is not in the group.
///
/// # Arguments
///
/// * `proximity` - The settings, without the group and the object.
fn weights(proximity: WeightProximity) -> [Option<f32>; 3] {
    let points = [[1.0, 0.0, 0.0], [3.0, 0.0, 0.0], [4.0, 0.0, 0.0]];
    let mut line = mesh(&points, &[], &[]);
    let old = [Some(0.5), Some(0.5), None];
    line.set_weights(Weights::default().with_group("near", old))
        .unwrap();
    let proximity = WeightProximity {
        group: "near".to_owned(),
        object: Some(OBJECT),
        ..proximity
    };
    let places = Places::default().with(OBJECT, Affine3A::IDENTITY);
    let places = places.with_mesh(OBJECT, Arc::new(cube()));
    let changed = proximity.apply(&line, &places).unwrap();
    [0, 1, 2].map(|vertex| changed.weights().find(vertex, 0))
}

#[test]
fn weights_come_from_the_distance() {
    for (measures, [near, far]) in [
        (Measure::Object, [1.0, 3.0]),
        (Measure::Surface, [0.0, 2.0]),
        (Measure::Edges, [1.0, 5.0_f32.sqrt()]),
        (Measure::Vertices, [2.0_f32.sqrt(), 6.0_f32.sqrt()]),
    ] {
        let proximity = WeightProximity {
            measures,
            highest: 4.0,
            ..WeightProximity::default()
        };
        let [one, other, outside] = weights(proximity);
        assert!(
            (one.unwrap() - near / 4.0).abs() < 1e-5,
            "{measures:?} {one:?}"
        );
        assert!(
            (other.unwrap() - far / 4.0).abs() < 1e-5,
            "{measures:?} {other:?}"
        );
        assert_eq!(outside, None);
    }
}

#[test]
fn weights_can_be_higher_near_the_object() {
    let near = WeightProximity {
        lowest: 3.0,
        highest: 1.0,
        ..WeightProximity::default()
    };
    assert_eq!(weights(near.clone()), [Some(1.0), Some(0.0), None]);
    let half = WeightProximity {
        is_inverted: true,
        strength: 0.5,
        ..near
    };
    assert_eq!(weights(half), [Some(0.25), Some(0.75), None]);
    let far = Affine3A::from_translation(Vec3::X * 2.0);
    let places = Places::default().with(OBJECT, far);
    let nobody = WeightProximity::default();
    assert_eq!(nobody.apply(&cube(), &places).unwrap(), cube());
}
