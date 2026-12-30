//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Cuts the faces and rounds them", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let levels = (part * 3.0).round() as u32;
    let narrow = |[x, y, z]: [f32; 3]| match y > 0.0 {
        true => [x * 0.6, y * 1.15, z * 0.6],
        false => [x * 1.05, y * 1.15, z * 1.05],
    };
    let sample = Sample::cube(1).moved(narrow);
    let sample = match levels {
        0 => sample,
        _ => sample.outlined().set("levels", levels),
    };
    sample.says(format!("× {levels}"))
}
