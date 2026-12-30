//! The example of the modifier.

use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson =
    ModifierLesson::new("Gives relief with a pattern or an image", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let strength = 0.9 * part;
    Sample::grid(20)
        .set("pattern", "Clouds")
        .set("strength", strength)
        .set("detail", 1)
        .says(format!("{strength:.2} m"))
}
