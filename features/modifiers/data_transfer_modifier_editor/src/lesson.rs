//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Paint, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new(
    "Copies the seams, the folds or the weights of another object",
    sample,
);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let height = |[_, y, _]: [f32; 3]| y + 0.5;
    let ball = |side: f32| {
        let ball = Sample::ball(16, 10);
        ball.moved(|[x, y, z]| [x * 0.65 + side, y * 0.65, z * 0.65])
    };
    let other = ball(-0.5).weighted(height);
    ball(0.5)
        .weighted(|_| 0.0)
        .set("matches", "Number")
        .set("weights", true)
        .set("strength", part)
        .set_object("object", Sample::OTHER)
        .with_mesh(Sample::OTHER, [0.0; 3], other)
        .painted(Paint::Weights)
}
