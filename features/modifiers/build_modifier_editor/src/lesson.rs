//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Shows the faces one by one", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    Sample::ball(16, 10)
        .set("moment", part)
        .set("duration", 1.0)
        .says(format!("{:.0} %", part * 100.0))
}
