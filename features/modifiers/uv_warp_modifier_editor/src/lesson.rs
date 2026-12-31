//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Paint, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Moves, turns or resizes the texture", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let angle = 0.75 * part;
    let size = 1.0 + 0.6 * part;
    Sample::grid(4)
        .mapped(|[x, _, z]| [x / 1.6 + 0.5, z / 1.6 + 0.5])
        .set("map", "UV")
        .set("angle", angle)
        .set("scale", [size, size])
        .painted(Paint::Squares)
        .says(format!("{:.0}°", angle.to_degrees()))
}
