//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};
use std::f32::consts::PI;

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Twists, bends, tapers or stretches", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let angle = PI * 0.9 * part;
    Sample::column(4, 14, 0.45, 1.3)
        .set("kind", "Twist")
        .set("axis", "Y")
        .set("angle", angle)
        .says(format!("{:.0}°", angle.to_degrees()))
}
