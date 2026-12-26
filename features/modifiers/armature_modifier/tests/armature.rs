use armature_modifier::{Armature, BoundBone, Uses};
use edit_mesh_types::{EditMesh, Weight, Weights};
use engine_api::ecs::Entity;
use glam::{Affine3A, Mat3, Quat, Vec3};
use mesh_testing::mesh;
use modeling_types::{Modifier, Places};
use std::f32::consts::PI;

const BONES: [Entity; 2] = [Entity::new(1, 0), Entity::new(2, 0)];

/// Points around a bone along X, that follow it and the next one from nothing to everything.
fn arm() -> EditMesh {
    let points = [[0.0, 1.0, 0.0], [1.0, 1.0, 0.0], [2.0, 1.0, 0.0]];
    let mut arm = mesh(&points, &[], &[]);
    let vertices = points.map(|[x, ..]| {
        let value = x / 2.0;
        let weights = [(0, 1.0 - value), (1, value)].into_iter();
        weights
            .map(|(group, value)| Weight { group, value })
            .collect()
    });
    let names = ["upper", "lower"].map(str::to_owned).to_vec();
    arm.set_weights(Weights::new(names, vertices.to_vec()).unwrap())
        .unwrap();
    arm
}

/// Bends the arm once the second bone moved.
///
/// # Arguments
///
/// * `settings` - The modifier, without its bones.
/// * `place` - Where the second bone is, that was at the center.
fn bent(settings: Armature, place: Affine3A) -> Vec<Vec3> {
    let bones = BONES
        .iter()
        .zip(["upper", "lower"])
        .map(|(bone, name)| BoundBone {
            name: name.to_owned(),
            bone: *bone,
            rest: Affine3A::IDENTITY,
            ends: vec![Vec3::X],
        });
    let armature = Armature {
        bones: bones.collect(),
        ..settings
    };
    let places = Places::default().with(BONES[0], Affine3A::IDENTITY);
    let result = armature
        .apply(&arm(), &places.with(BONES[1], place))
        .unwrap();
    result.positions().to_vec()
}

#[test]
fn a_twist_keeps_its_thickness_when_asked() {
    let twist = Affine3A::from_quat(Quat::from_rotation_x(PI * 0.9));
    let thickness = |keeps_volume| {
        let settings = Armature {
            keeps_volume,
            ..Armature::default()
        };
        let ends = bent(settings, twist);
        assert!(ends[0].distance(Vec3::Y) < 1e-5);
        assert!(ends[2].distance(twist.transform_point3(Vec3::new(2.0, 1.0, 0.0))) < 1e-5);
        ends[1].with_x(0.0).length()
    };
    assert!(thickness(false) < 0.2, "{}", thickness(false));
    assert!((thickness(true) - 1.0).abs() < 1e-5, "{}", thickness(true));
}

#[test]
fn moves_and_sizes_are_mixed_the_same_way() {
    let place =
        Affine3A::from_scale_rotation_translation(Vec3::splat(3.0), Quat::IDENTITY, Vec3::Z);
    for keeps_volume in [false, true] {
        let settings = Armature {
            keeps_volume,
            ..Armature::default()
        };
        let ends = bent(settings, place);
        assert!(
            ends[1].distance(Vec3::new(2.0, 2.0, 0.5)) < 1e-5,
            "{}",
            ends[1]
        );
    }
}

#[test]
fn a_vertex_far_from_the_bones_stays() {
    let settings = Armature {
        uses: Uses::Distance,
        reach: 1.2,
        ..Armature::default()
    };
    let ends = bent(settings, Affine3A::from_translation(Vec3::Z));
    assert!(
        ends[0].distance(Vec3::new(0.0, 1.0, 0.5)) < 1e-5,
        "{}",
        ends[0]
    );
    assert_eq!(ends[2], Vec3::new(2.0, 1.0, 0.0));
}

#[test]
fn a_bone_that_is_gone_is_told() {
    let lost = BoundBone {
        bone: BONES[0],
        ..BoundBone::default()
    };
    let armature = Armature {
        bones: vec![lost],
        ..Armature::default()
    };
    assert!(armature.apply(&arm(), &Places::default()).is_err());
    assert_eq!(
        Armature::default()
            .apply(&arm(), &Places::default())
            .unwrap(),
        arm()
    );
}

#[test]
fn a_flat_or_slanted_bone_moves_what_follows_it_alone() {
    let slanted = Mat3::from_cols(Vec3::X, Vec3::new(0.8, 1.0, 0.0), Vec3::Z * 2.0);
    let flat = Mat3::from_diagonal(Vec3::new(1.0, 0.0, 1.0));
    for matrix in [slanted, flat, -slanted, Mat3::ZERO] {
        let place = Affine3A::from_mat3_translation(matrix, Vec3::Z);
        let settings = Armature {
            keeps_volume: true,
            ..Armature::default()
        };
        let ends = bent(settings, place);
        let expected = place.transform_point3(Vec3::new(2.0, 1.0, 0.0));
        assert!(ends[2].distance(expected) < 1e-4, "{} {expected}", ends[2]);
        assert!(ends.iter().all(|end| end.is_finite()), "{ends:?}");
    }
}
