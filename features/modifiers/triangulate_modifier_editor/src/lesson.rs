//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Cuts every face into triangles", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let least = match part {
        0.0..0.3 => 9,
        0.3..0.7 => 5,
        _ => 4,
    };
    Sample::column(8, 1, 0.62, 0.9).set("least_vertices", least)
}
