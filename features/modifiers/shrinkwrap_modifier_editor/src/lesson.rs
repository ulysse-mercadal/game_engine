//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Sticks the mesh to another object", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let distance = 0.55 * (1.0 - part) + 0.02;
    Sample::grid(14)
        .moved(|[x, _, z]| [x * 0.5, 0.7, z * 0.5])
        .set("distance", distance)
        .set_object("object", Sample::OTHER)
        .with_mesh(Sample::OTHER, [0.0, -0.25, 0.0], Sample::ball(16, 10))
        .says(format!("{distance:.2} m"))
}
