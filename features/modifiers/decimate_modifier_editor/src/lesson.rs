//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Removes faces and keeps the shape", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let ratio = 1.0 - 0.85 * part;
    Sample::ball(24, 14)
        .set("ratio", ratio)
        .says(format!("{:.0} %", ratio * 100.0))
}
