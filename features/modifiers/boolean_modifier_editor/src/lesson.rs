//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Digs, adds or keeps what another object touches", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let at = 1.0 - 0.55 * part;
    let other = Sample::cube(1).moved(|place| place.map(|along| along * 0.62));
    Sample::cube(1)
        .set("operation", "Difference")
        .set_object("object", Sample::OTHER)
        .with_mesh(Sample::OTHER, [at; 3], other)
}
