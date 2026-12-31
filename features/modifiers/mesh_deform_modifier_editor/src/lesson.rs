//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Deforms by following another mesh around it", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let pull = |[x, y, z]: [f32; 3]| match x > 0.0 {
        true => [x + 0.4 * part, y * (1.0 + 0.5 * part) + 0.15 * part, z],
        false => [x, y, z],
    };
    let cage = Sample::cube(1).moved(|[x, y, z]| [x * 1.15 - 0.1, y * 1.15, z * 1.15]);
    Sample::ball(16, 10)
        .moved(|[x, y, z]| [x * 0.75 - 0.1, y * 0.75, z * 0.75])
        .set("rest", cage.places())
        .set_object("cage", Sample::OTHER)
        .with_mesh(Sample::OTHER, [0.0; 3], cage.moved(pull))
}
