//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new(
    "Smooths how light goes over the mesh, except on sharp angles",
    sample,
);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let angle = 30.0 * part;
    Sample::column(20, 1, 0.6, 0.95)
        .set("angle", angle.to_radians())
        .says(format!("{angle:.0}°"))
}
