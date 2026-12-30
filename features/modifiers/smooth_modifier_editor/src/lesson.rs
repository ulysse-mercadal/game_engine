//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Softens the bumps", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let repeat = (part * 8.0).round() as u32;
    Sample::cube(7)
        .shaken(0.08)
        .set("repeat", repeat)
        .says(format!("× {repeat}"))
}
