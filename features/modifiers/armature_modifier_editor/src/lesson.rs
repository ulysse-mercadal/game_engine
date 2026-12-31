//! The example of the modifier.

use engine_api::ecs::Entity;
use glam::{Affine3A, Vec3};
use modeling_editor_types::{ModifierLesson, Sample};
use serde_json::json;

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Bends the mesh with the bones of a skeleton", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    const HALF: f32 = 0.65;
    let rest = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
    let bone = |bone: Entity, low: f32, high: f32| {
        let rest: Vec<_> = rest.into_iter().chain([low, 0.0]).collect();
        json!({
            "name": "",
            "bone": bone,
            "rest": rest,
            "ends": [[0.0, high, 0.0]],
        })
    };
    let bones = vec![
        bone(Sample::OTHER, -HALF, 0.0),
        bone(Sample::SECOND, 0.0, HALF),
    ];
    let turn = Affine3A::from_rotation_z(-1.2 * part);
    let end = turn.transform_point3(Vec3::Y * HALF);
    let low = Affine3A::from_translation(-Vec3::Y * HALF);
    Sample::column(8, 14, 0.22, 2.0 * HALF)
        .set_object("skeleton", Sample::OTHER)
        .set("bones", bones)
        .set("uses", "Distance")
        .with_placed(Sample::OTHER, low, None)
        .with_placed(Sample::SECOND, turn, None)
        .line(&[[0.0, -HALF, 0.0], [0.0; 3], end.to_array()])
}
