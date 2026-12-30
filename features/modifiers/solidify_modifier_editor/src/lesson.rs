//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Gives a thickness to a surface", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let thickness = 0.24 * part;
    Sample::grid(8)
        .moved(|[x, _, z]| [x * 0.9, 0.34 * (x * 2.0).cos() - 0.1, z * 0.7])
        .set("thickness", thickness)
        .says(format!("{thickness:.2} m"))
}
