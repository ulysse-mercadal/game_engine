//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Only keeps the vertices of a group", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    Sample::ball(16, 12)
        .weighted(|[_, y, _]| 0.5 + y / 1.2)
        .set("group", Sample::GROUP)
        .set("threshold", 0.6 * part)
        .set("is_smooth", true)
}
