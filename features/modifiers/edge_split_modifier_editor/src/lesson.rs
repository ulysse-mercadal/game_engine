//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Detaches the faces along the sharp edges", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    Sample::cube(1)
        .moved(|place| place.map(|along| along * 0.82))
        .set("cuts_sharp", true)
        .spread(0.24 * part)
}
