//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Makes the mesh again with regular faces", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let size = 0.3 - 0.2 * part;
    Sample::ball(9, 5)
        .set("size", size)
        .says(format!("{size:.2} m"))
}
