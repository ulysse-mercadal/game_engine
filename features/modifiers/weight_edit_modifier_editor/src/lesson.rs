//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Paint, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Changes the weights of a group with a curve", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    Sample::ball(18, 14)
        .weighted(|[_, y, _]| y / 1.2 + 0.5)
        .set("group", Sample::GROUP)
        .set("fade", "Sharp")
        .set("strength", part)
        .painted(Paint::Weights)
        .says(format!("{:.0} %", part * 100.0))
}
