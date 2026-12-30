//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};
use std::f32::consts::TAU;

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Turns a profile around an axis", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let profile = [
        [0.12, 0.6, 0.0],
        [0.34, 0.52, 0.0],
        [0.4, 0.3, 0.0],
        [0.2, 0.08, 0.0],
        [0.24, -0.1, 0.0],
        [0.5, -0.42, 0.0],
        [0.42, -0.6, 0.0],
    ];
    let edges = [[0, 1], [1, 2], [2, 3], [3, 4], [4, 5], [5, 6]];
    let angle = TAU * part.max(0.01);
    Sample::lines(&profile, &edges)
        .set("angle", -angle)
        .set("steps", 28)
        .line(&[[0.0, -0.8, 0.0], [0.0, 0.8, 0.0]])
        .line(&profile)
        .says(format!("{:.0}°", angle.to_degrees()))
}
