//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Ties vertices to an object that pulls them", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let rest = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    Sample::grid(14)
        .moved(|[x, y, z]| [x, y - 0.2, z])
        .set("rest", rest)
        .set("radius", 0.7)
        .set_object("object", Sample::OTHER)
        .with_object(Sample::OTHER, [0.0, 0.7 * part, 0.0])
}
