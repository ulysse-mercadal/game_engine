//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new(
    "Turns how light goes over the faces, without changing the shape",
    sample,
);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    Sample::cube(1)
        .smooth()
        .set("strength", part)
        .says(format!("{:.0} %", part * 100.0))
}
