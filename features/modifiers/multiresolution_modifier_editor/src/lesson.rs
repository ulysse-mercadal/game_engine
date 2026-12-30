//! The example of the modifier.

use mesh_levels_types::with_level_count;
use modeling_editor_types::{ModifierLesson, Sample};

/// Shows what the modifier does.
pub const LESSON: ModifierLesson = ModifierLesson::new("Adds levels of detail to sculpt", sample);

/// What there is at some point of the example.
///
/// # Arguments
///
/// * `part` - From 0 at the start to 1 at the end.
fn sample(part: f32) -> Sample {
    let levels = (part * 3.0).round() as u32;
    let mut sample = Sample::column(4, 2, 0.75, 1.0);
    sample.mesh = with_level_count(&sample.mesh, 3);
    sample
        .set("levels", levels)
        .set("sculpt_levels", levels)
        .says(format!("× {levels}"))
}
