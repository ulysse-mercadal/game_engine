//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new(
    "Pushes the mesh towards a sphere, a cylinder or a box",
    sample,
);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    Sample::cube(6)
        .set("factor", part)
        .set("radius", 0.68)
        .says(format!("{:.0} %", part * 100.0))
}
