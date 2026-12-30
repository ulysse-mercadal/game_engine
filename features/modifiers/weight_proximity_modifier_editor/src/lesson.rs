//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Paint, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Gives weight from the distance to an object", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let at = [1.1 * part - 0.55, 0.16, 0.35 - 0.6 * part];
    Sample::grid(18)
        .weighted(|_| 0.0)
        .set("group", Sample::GROUP)
        .set("highest", 0.9)
        .set("is_inverted", true)
        .set_object("object", Sample::OTHER)
        .with_object(Sample::OTHER, at)
        .painted(Paint::Weights)
}
