//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Repeats the mesh several times", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let count = 1 + (part * 3.0).round() as u32;
    Sample::cube(1)
        .moved(|[x, y, z]| [x * 0.42 - 0.78, y * 0.42, z * 0.42])
        .set("count", count)
        .set("relative_offset", [1.24, 0.0, 0.0])
        .says(format!("× {count}"))
}
