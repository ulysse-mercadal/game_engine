//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Turns each edge into a bar", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let thickness = 0.14 - 0.1 * part;
    Sample::ball(8, 6)
        .set("thickness", thickness)
        .says(format!("{thickness:.2} m"))
}
