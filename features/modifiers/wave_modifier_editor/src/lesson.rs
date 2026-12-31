//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Makes waves go over the mesh", sample).in_loop();

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    const LENGTH: f32 = 0.55;
    Sample::grid(24)
        .set("height", 0.1)
        .set("length", LENGTH)
        .set("starts_at", -4.0)
        .set("moment", part * LENGTH)
}
