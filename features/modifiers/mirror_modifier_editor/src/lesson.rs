//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Make one side, and the other one makes itself", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let half = |[x, y, z]: [f32; 3]| {
        let along = x + 0.5;
        let is_pulled = along > 0.7 && y > 0.0;
        let up = if is_pulled { 0.45 * part } else { 0.0 };
        [along * 0.75, y * 0.8 + up, z * 0.8]
    };
    Sample::cube(3).moved(half).set("x", true).line(&[
        [0.0, -0.75, 0.6],
        [0.0, 0.75, 0.6],
        [0.0, 0.75, -0.6],
    ])
}
