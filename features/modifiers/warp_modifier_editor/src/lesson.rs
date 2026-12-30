//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Stretches an area from an object to another one", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let from = [-0.3, -0.2, 0.1];
    Sample::grid(18)
        .moved(|[x, _, z]| [x, -0.2, z])
        .set("radius", 0.6)
        .set("strength", part)
        .set_object("from", Sample::OTHER)
        .set_object("to", Sample::SECOND)
        .with_object(Sample::OTHER, from)
        .with_object(Sample::SECOND, [0.25, 0.45, 0.1])
        .line(&[from, [0.25, 0.45, 0.1]])
}
