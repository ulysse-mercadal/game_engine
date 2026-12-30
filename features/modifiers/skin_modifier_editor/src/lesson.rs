//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Gives a thickness to simple edges", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let places = [
        [0.0, -0.65, 0.0],
        [0.0, 0.0, 0.0],
        [-0.45, 0.6, 0.0],
        [0.45, 0.5, 0.1],
    ];
    let radius = 0.02 + 0.15 * part;
    Sample::lines(&places, &[[0, 1], [1, 2], [1, 3]])
        .outlined()
        .set("radius", radius)
        .says(format!("{radius:.2} m"))
}
