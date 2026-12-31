//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Paint, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Combines the weights of two groups", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let around = |center: [f32; 2]| {
        move |[x, _, z]: [f32; 3]| 1.1 - (x - center[0]).hypot(z - center[1]) / 0.7
    };
    Sample::grid(18)
        .weighted(around([-0.36, 0.05]))
        .weighted_in("Other", around([0.4, -0.1]))
        .set("group", Sample::GROUP)
        .set("other", "Other")
        .set("mix", "Add")
        .set("strength", part)
        .painted(Paint::Weights)
}
