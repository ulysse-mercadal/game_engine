//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Rounds the sharp edges", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let width = 0.22 * part;
    Sample::cube(1)
        .set("width", width)
        .set("segments", 4)
        .says(format!("{width:.2} m"))
}
